// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The walk that finds the uses of a module binding that can change the module (AD-566, #2117):
//! each use that escapes a module is kept with its kind and its place.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use archkeel_facts::data::GapEffect;
use archkeel_facts::ids::ModuleName;
use archkeel_facts::vocab::RouteWithheld;
use archkeel_facts::{GapFact, Record};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprAttribute, ExprCall, ExprContext, Stmt};
use ruff_text_size::{Ranged, TextRange};

use super::super::module_scopes::{definition, resolve, Resolved, Scope};
use super::super::{binders::Binders, statement, uses_scan::Scan};
use crate::module::{import_bindings, EvidenceMap, Module};

/// The attributes of a module that are its namespace.
pub(super) const NAMESPACE: [&str; 4] = ["__dict__", "__all__", "__setattr__", "__delattr__"];

/// What one imported name is in a module.
pub(super) enum Binding<'a> {
    /// `import a.b` (the name `a`), `import a.b as c`, `from a import b` where `a.b` is a module.
    Module(&'a str),
    /// `from a import x` where `a.x` is no module of the scan: the origin of the name.
    Attribute(&'a str, &'a str),
}

/// The modules that escape and the written sites that expose their namespaces.
#[derive(Default)]
pub(crate) struct Escapes {
    pub(in crate::survey) modules: HashSet<String>,
    pub(in crate::survey) unmeasured: HashSet<String>,
    sites: BTreeMap<(String, String, RouteWithheld), Affected>,
    evidence: EvidenceMap,
}

pub(super) struct Site {
    pub(super) id: String,
    pub(super) span: Option<std::ops::Range<usize>>,
    pub(super) operation: Option<statement::AnchoredStatement>,
}

struct Affected {
    span: Option<std::ops::Range<usize>>,
    targets: BTreeSet<String>,
    operation: Option<statement::AnchoredStatement>,
}

impl Escapes {
    pub(super) fn record(
        &mut self,
        source: &str,
        site: Site,
        kind: RouteWithheld,
        affected: Vec<String>,
    ) {
        self.modules.extend(affected.iter().cloned());
        let found = self
            .sites
            .entry((source.to_owned(), site.id, kind))
            .or_insert_with(|| Affected {
                span: site.span,
                targets: BTreeSet::new(),
                operation: site.operation,
            });
        found.targets.extend(affected);
    }

    pub(in crate::survey) fn gaps(
        self,
        covered: &HashMap<&str, Vec<std::ops::Range<usize>>>,
        evidence: &mut EvidenceMap,
        outside_caller: Option<&str>,
    ) -> Vec<Record<GapFact>> {
        let mut cited = self.evidence;
        self.sites
            .into_iter()
            .filter_map(|((source, id, kind), affected)| {
                let Affected {
                    span,
                    targets,
                    operation,
                } = affected;
                let enclosed = span.is_some_and(|span| {
                    covered
                        .get(source.as_str())
                        .into_iter()
                        .flatten()
                        .any(|outer| outer.start <= span.start && outer.end >= span.end)
                });
                if enclosed && (kind != RouteWithheld::EscapedWrite || !targets.is_empty()) {
                    return None;
                }
                if let Some(location) = cited.remove(&id) {
                    evidence.insert(id.clone(), location);
                }
                let (_, mut gap) = super::super::targets::site_gap(
                    kind.as_str(),
                    "module namespace can change",
                    &source,
                    &id,
                );
                let GapFact::SourceResolutionGap(data) = &mut gap.data else {
                    return Some(gap);
                };
                if matches!(
                    kind,
                    RouteWithheld::EscapedName | RouteWithheld::EscapedValue
                ) {
                    gap.title
                        .push_str("; the use hands on the module without locating a write");
                    data.reason = Some(gap.title.clone());
                }
                if let (Some(operation), Some(location)) = (operation, evidence.get(&id)) {
                    data.file = Some(location.file.clone());
                    data.line = Some(location.line);
                    let (site_kind, site) = statement::namespace_site(
                        kind == RouteWithheld::EscapedWrite && outside_caller.is_none(),
                        &location.file,
                        outside_caller.unwrap_or(&source),
                        operation,
                        &targets,
                    );
                    data.runtime_site_kind = site.as_ref().map(|_| site_kind);
                    data.runtime_site = site;
                }
                data.runtime_hazard = data.runtime_site.is_some();
                data.window_inventory_incomplete = data.runtime_site.is_none();
                data.effect = Some(
                    if kind == RouteWithheld::EscapedWrite && targets.is_empty() {
                        GapEffect::EveryModule
                    } else {
                        GapEffect::Symbols {
                            modules: targets.into_iter().map(ModuleName::new).collect(),
                        }
                    },
                );
                Some(gap)
            })
            .collect()
    }
}

pub(super) struct Uses<'s, 'm> {
    pub(super) module: &'m Module,
    pub(super) scan: &'s Scan<'m>,
    pub(super) names: &'s HashMap<&'m str, Vec<Binding<'m>>>,
    pub(super) binders: &'s Binders,
    pub(super) found: &'s mut Escapes,
    pub(super) statement: Option<TextRange>,
    pub(super) item: statement::ItemPath,
    pub(super) local: HashMap<String, Local>,
    pub(super) in_class: bool,
    pub(super) scopes: Vec<Scope>,
    pub(super) assignment_target: Option<TextRange>,
}

#[derive(PartialEq, Eq)]
pub(super) enum Local {
    Import,
    Alias,
}

impl Uses<'_, '_> {
    fn denotes(&self, expr: &Expr) -> Vec<String> {
        match expr {
            Expr::Name(node) => {
                let kinds = self.names.get(node.id.as_str());
                kinds
                    .into_iter()
                    .flatten()
                    .filter_map(|kind| self.name(kind))
                    .collect()
            }
            Expr::Attribute(node) => self
                .denotes(&node.value)
                .into_iter()
                .map(|module| format!("{module}.{}", node.attr.as_str()))
                .filter(|child| self.scan.modules.contains(child.as_str()))
                .collect(),
            Expr::Call(call) => literal_import(call)
                .filter(|name| self.scan.modules.contains(name))
                .map(str::to_owned)
                .into_iter()
                .collect(),
            _ => Vec::new(),
        }
    }

    fn name(&self, kind: &Binding<'_>) -> Option<String> {
        match kind {
            Binding::Module(module) => Some((*module).to_owned()),
            Binding::Attribute(anchor, symbol) => self.scan.module_value(anchor, symbol, 0),
        }
    }

    fn by_import(&self, expr: &Expr) -> bool {
        let Expr::Name(node) = expr else { return false };
        self.names
            .get(node.id.as_str())
            .into_iter()
            .flatten()
            .any(|kind| matches!(kind, Binding::Attribute(..)))
    }

    fn escape(
        &mut self,
        possible: Vec<String>,
        exact: Vec<String>,
        kind: RouteWithheld,
        expr: &Expr,
    ) {
        self.found
            .modules
            .extend(possible.iter().flat_map(|name| self.scan.below(name)));
        // A literal load already has its own receipt.
        if !matches!(expr, Expr::Call(_)) {
            self.found.unmeasured.extend(
                possible
                    .iter()
                    .filter(|name| !exact.contains(name))
                    .flat_map(|name| self.scan.below(name)),
            );
        }
        let affected: Vec<_> = exact
            .iter()
            .flat_map(|name| self.scan.below(name))
            .collect();
        if affected.is_empty() {
            return;
        }
        self.record_operation(expr, kind, affected);
    }

    fn record_operation(&mut self, expr: &Expr, kind: RouteWithheld, affected: Vec<String>) {
        let id = self.module.evidence(&mut self.found.evidence, expr);
        let range = self.statement.unwrap_or_else(|| expr.range());
        let operation = statement::anchored(self.module, &self.item, &range);
        self.found.record(
            &self.module.name,
            Site {
                id,
                span: Some(Module::span(expr)),
                operation,
            },
            kind,
            affected,
        );
    }

    fn cite_namespace_import(&mut self, stmt: &Stmt) {
        if !matches!(stmt, Stmt::ImportFrom(_)) {
            return;
        }
        let id = self.module.evidence_id(stmt);
        let key = (
            self.module.name.clone(),
            id,
            RouteWithheld::EscapedNamespace,
        );
        let Some(site) = self.found.sites.get_mut(&key) else {
            return;
        };
        site.operation = statement::anchored(self.module, &self.item, stmt);
        self.module.evidence(&mut self.found.evidence, stmt);
    }
    /// An attribute of a module binding: true when the use is decided (harmless or escaped).
    fn attribute(&mut self, node: &ExprAttribute, expr: &Expr) -> bool {
        let base = self.denotes(&node.value);
        if base.is_empty() {
            return false;
        }
        let load = node.ctx == ExprContext::Load && !NAMESPACE.contains(&node.attr.as_str());
        let child = self.denotes(expr);
        if !load {
            let kind = if node.ctx.is_load() {
                RouteWithheld::EscapedNamespace
            } else {
                RouteWithheld::EscapedWrite
            };
            if kind == RouteWithheld::EscapedWrite && !self.exact_receiver(&node.value, expr) {
                self.escape(base, Vec::new(), kind, expr);
                self.record_operation(expr, kind, Vec::new());
            } else {
                self.escape(Vec::new(), base, kind, expr);
            }
        } else if !child.is_empty() {
            self.escape(Vec::new(), child, RouteWithheld::EscapedChildModule, expr);
        }
        true
    }

    fn exact_receiver(&self, receiver: &Expr, target: &Expr) -> bool {
        let Expr::Name(name) = receiver else {
            return false;
        };
        let name = name.id.as_str();
        self.assignment_target == Some(target.range())
            && self.local.get(name) == Some(&Local::Import)
            && resolve(&self.scopes, name) == Resolved::Imported
            && matches!(
                self.names.get(name).map(Vec::as_slice),
                Some([Binding::Module(_)])
            )
    }

    fn alias_write(&mut self, node: &ExprAttribute, expr: &Expr) -> bool {
        let Expr::Name(name) = &*node.value else {
            return false;
        };
        if node.ctx.is_load()
            || self.in_class
            || self.local.get(name.id.as_str()) != Some(&Local::Alias)
        {
            return false;
        }
        self.record_operation(expr, RouteWithheld::EscapedWrite, Vec::new());
        true
    }

    fn foreign_value_write(&mut self, node: &ExprAttribute, expr: &Expr) -> bool {
        if node.ctx.is_load() {
            return false;
        }
        let foreign = match &*node.value {
            Expr::Name(name) => resolve(&self.scopes, name.id.as_str()) == Resolved::Imported,
            Expr::Attribute(base) => {
                base.attr.as_str() == "__class__"
                    || (!self.denotes(&base.value).is_empty()
                        && self.denotes(&node.value).is_empty())
            }
            _ => false,
        };
        if foreign {
            self.record_operation(expr, RouteWithheld::EscapedWrite, Vec::new());
        }
        foreign
    }

    fn module_import(&self, name: &str) -> bool {
        let Some([binding]) = self.names.get(name).map(Vec::as_slice) else {
            return false;
        };
        self.binders.count(name) == Some(1)
            && self
                .name(binding)
                .is_some_and(|module| self.scan.modules.contains(module.as_str()))
    }

    fn assigned(&self, stmt: &Stmt) -> Option<String> {
        let Stmt::Assign(assign) = stmt else {
            return None;
        };
        let ([Expr::Name(target)], Expr::Name(value)) = (assign.targets.as_slice(), &*assign.value)
        else {
            return None;
        };
        let name = target.id.as_str();
        (self.local.get(value.id.as_str()) == Some(&Local::Import)
            && self.binders.count(name) == Some(1))
        .then(|| name.to_owned())
    }

    fn learn(&mut self, stmt: &Stmt, introduced: &mut Vec<String>) {
        if let Some(name) = self.assigned(stmt) {
            introduced.push(name.clone());
            self.local.insert(name, Local::Alias);
        }
        for name in import_bindings(stmt) {
            if self.module_import(&name) {
                introduced.push(name.clone());
                self.local.insert(name, Local::Import);
            }
        }
    }
}

impl<'a> Visitor<'a> for Uses<'_, '_> {
    fn visit_body(&mut self, body: &'a [Stmt]) {
        let mut introduced = Vec::new();
        for stmt in body {
            self.visit_stmt(stmt);
            if !self.in_class {
                self.learn(stmt, &mut introduced);
            }
        }
        for name in introduced {
            self.local.remove(&name);
        }
    }

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        self.cite_namespace_import(stmt);
        let outer = self.statement.replace(stmt.range());
        let outer_target = self.assignment_target.take();
        if let Stmt::Assign(node) = stmt {
            if let [target] = node.targets.as_slice() {
                self.assignment_target = Some(target.range());
            }
        }
        let in_class = self.in_class;
        let entered = self.item.enter(stmt);
        // A method does not inherit the bindings of its class body.
        self.in_class |= matches!(stmt, Stmt::ClassDef(_));
        if let Some((scope, body)) = definition(self, stmt) {
            self.scopes.push(scope);
            self.visit_body(body);
            self.scopes.pop();
        } else {
            visitor::walk_stmt(self, stmt);
        }
        if entered {
            self.item.leave();
        }
        self.in_class = in_class;
        self.statement = outer;
        self.assignment_target = outer_target;
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::ListComp(node) => {
                self.comprehension(&node.generators, [Some(&node.elt), None]);
                return;
            }
            Expr::SetComp(node) => {
                self.comprehension(&node.generators, [Some(&node.elt), None]);
                return;
            }
            Expr::Generator(node) => {
                self.comprehension(&node.generators, [Some(&node.elt), None]);
                return;
            }
            Expr::DictComp(node) => {
                self.comprehension(&node.generators, [node.key.as_deref(), Some(&node.value)]);
                return;
            }
            _ => {}
        }
        if let Expr::Attribute(node) = expr {
            if self.alias_write(node, expr)
                || self.attribute(node, expr)
                || self.foreign_value_write(node, expr)
            {
                return;
            }
        }
        let bare = self.denotes(expr);
        if !bare.is_empty() {
            let by_name = self.by_import(expr);
            let kind = if by_name {
                RouteWithheld::EscapedName
            } else {
                RouteWithheld::EscapedValue
            };
            // A load alone does not hand its result on; the loader has its own receipt.
            let exact = match expr {
                Expr::Call(_) => Vec::new(),
                Expr::Name(node) if node.ctx != ExprContext::Load => Vec::new(),
                _ => self.denotes(expr),
            };
            self.escape(bare, exact, kind, expr);
        }
        visitor::walk_expr(self, expr);
    }
}

/// The module that `importlib.import_module("m")` or `__import__("m")` names.
fn literal_import(call: &ExprCall) -> Option<&str> {
    let name = match &*call.func {
        Expr::Name(node) => node.id.as_str(),
        Expr::Attribute(node) => node.attr.as_str(),
        _ => return None,
    };
    if name != "import_module" && name != "__import__" {
        return None;
    }
    match call.arguments.args.first()? {
        Expr::StringLiteral(text) => Some(text.value.to_str()),
        _ => None,
    }
}
