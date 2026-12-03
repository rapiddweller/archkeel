// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The walk that finds the uses of a module binding that can change the module (AD-566, #2117):
//! each use that escapes a module is kept with its kind and its place.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use archkeel_facts::data::{GapEffect, RuntimeSite, RuntimeSiteKind, RuntimeWitness};
use archkeel_facts::ids::ModuleName;
use archkeel_facts::vocab::RouteWithheld;
use archkeel_facts::{GapFact, Record};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprAttribute, ExprCall, ExprContext, Stmt};
use ruff_text_size::{Ranged, TextRange};

use super::super::{binders::Binders, uses_scan::Scan};
use crate::module::{import_bindings, EvidenceMap, Module};

/// The attributes of a module that are its namespace.
pub(super) const NAMESPACE: [&str; 4] = ["__dict__", "__all__", "__setattr__", "__delattr__"];

/// What one imported name is in a module.
pub(super) enum Binding<'a> {
    /// `import a.b` (the name `a`), `import a.b as c`, `from a import b` where `a.b` is a module.
    Module(&'a str, Option<&'a str>),
    /// `from a import x` where `a.x` is no module of the scan: the origin of the name.
    Attribute(&'a str, &'a str, Option<&'a str>),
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
    pub(super) operation: Option<Operation>,
}

struct Affected {
    span: Option<std::ops::Range<usize>>,
    targets: BTreeSet<String>,
    operation: Option<Operation>,
}

pub(super) struct Operation {
    statement: String,
    alias: Option<Alias>,
}

#[derive(Clone)]
struct Alias {
    import: String,
    reexport: Option<(String, String)>,
}

impl Alias {
    fn is_open(&self, source: &str, ambiguous: &HashSet<&str>, written: &HashSet<String>) -> bool {
        ambiguous.contains(self.import.as_str())
            || written.contains(source)
            || self.reexport.as_ref().is_some_and(|(provider, import)| {
                written.contains(provider) || ambiguous.contains(import.as_str())
            })
    }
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
        (ambiguous, written): (&HashSet<&str>, &HashSet<String>),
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
                let unproved_alias = operation
                    .as_ref()
                    .and_then(|operation| operation.alias.as_ref())
                    .is_some_and(|alias| alias.is_open(&source, ambiguous, written));
                let enclosed = span.is_some_and(|span| {
                    covered
                        .get(source.as_str())
                        .into_iter()
                        .flatten()
                        .any(|outer| outer.start <= span.start && outer.end >= span.end)
                });
                if enclosed || unproved_alias {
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
                    let (site_kind, site) = namespace_site(
                        kind == RouteWithheld::EscapedWrite && outside_caller.is_none(),
                        gap.id.as_str(),
                        &location.file,
                        outside_caller.unwrap_or(&source),
                        operation.statement,
                        &targets,
                    );
                    data.runtime_site_kind = site.as_ref().map(|_| site_kind);
                    data.runtime_site = site;
                }
                data.runtime_hazard = data.runtime_site.is_some();
                data.window_inventory_incomplete = data.runtime_site.is_none();
                data.effect = Some(GapEffect::Symbols {
                    modules: targets.into_iter().map(ModuleName::new).collect(),
                });
                Some(gap)
            })
            .collect()
    }
}

fn namespace_site(
    writer: bool,
    id: &str,
    path: &str,
    caller: &str,
    statement: String,
    targets: &BTreeSet<String>,
) -> (RuntimeSiteKind, Option<RuntimeSite>) {
    if writer {
        return (
            RuntimeSiteKind::PythonWriter,
            Some(RuntimeSite {
                path: path.to_owned(),
                caller: caller.to_owned(),
                witness: RuntimeWitness::PythonWriter {
                    site_id: id.to_owned(),
                    statement,
                    modules: targets.iter().cloned().collect(),
                },
            }),
        );
    }
    (
        RuntimeSiteKind::PythonRuntime,
        RuntimeSite::exact(path, caller, id, &statement),
    )
}

pub(super) struct Uses<'s, 'm> {
    pub(super) module: &'m Module,
    pub(super) scan: &'s Scan<'m>,
    pub(super) names: &'s HashMap<&'m str, Vec<Binding<'m>>>,
    pub(super) binders: &'s Binders,
    pub(super) found: &'s mut Escapes,
    pub(super) statement: Option<TextRange>,
    pub(super) local: HashMap<String, LocalModule>,
    pub(super) in_class: bool,
}

#[derive(Clone)]
pub(super) struct LocalModule {
    module: String,
    route: Alias,
    alias: bool,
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
            Binding::Module(module, _) => Some((*module).to_owned()),
            Binding::Attribute(anchor, symbol, _) => self.scan.module_value(anchor, symbol, 0),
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
        (expr, alias): (&Expr, Option<Alias>),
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
        let id = self.module.evidence(&mut self.found.evidence, expr);
        let operation = self
            .statement
            .and_then(|range| self.module.source_of(&range))
            .or_else(|| self.module.source_of(expr))
            .map(|text| Operation {
                statement: super::super::statement::normalize(text),
                alias,
            });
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
        site.operation = self.module.source_of(stmt).map(|text| Operation {
            statement: super::super::statement::normalize(text),
            alias: None,
        });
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
            self.escape(Vec::new(), base, kind, (expr, None));
        } else if !child.is_empty() {
            self.escape(
                Vec::new(),
                child,
                RouteWithheld::EscapedChildModule,
                (expr, None),
            );
        }
        true
    }

    fn alias_write(&mut self, node: &ExprAttribute, expr: &Expr) -> bool {
        let Expr::Name(name) = &*node.value else {
            return false;
        };
        let Some(binding) = self
            .local
            .get(name.id.as_str())
            .filter(|binding| binding.alias && !node.ctx.is_load() && !self.in_class)
        else {
            return false;
        };
        self.escape(
            Vec::new(),
            vec![binding.module.clone()],
            RouteWithheld::EscapedWrite,
            (expr, Some(binding.route.clone())),
        );
        true
    }
    fn imported(&self, name: &str) -> Option<LocalModule> {
        if self.binders.count(name) != Some(1) {
            return None;
        }
        let (module, import, reexport) = match self.names.get(name)?.as_slice() {
            [Binding::Module(module, Some(import))] => (*module, *import, None),
            [Binding::Attribute(provider, name, Some(import))] => {
                let ((module, None), Some(site)) = self.scan.written_import(provider, name)? else {
                    return None;
                };
                (
                    module,
                    *import,
                    Some(((*provider).to_owned(), site.to_owned())),
                )
            }
            _ => return None,
        };
        self.scan.modules.contains(module).then(|| LocalModule {
            module: module.to_owned(),
            route: Alias {
                import: import.to_owned(),
                reexport,
            },
            alias: false,
        })
    }

    fn assigned(&self, stmt: &Stmt) -> Option<(String, LocalModule)> {
        let Stmt::Assign(assign) = stmt else {
            return None;
        };
        let ([Expr::Name(target)], Expr::Name(value)) = (assign.targets.as_slice(), &*assign.value)
        else {
            return None;
        };
        let name = target.id.as_str();
        // A written name can bind one import. Do not follow a value through another assignment.
        let source = self
            .local
            .get(value.id.as_str())
            .filter(|source| !source.alias)?;
        (self.binders.count(name) == Some(1)).then(|| {
            (
                name.to_owned(),
                LocalModule {
                    alias: true,
                    ..source.clone()
                },
            )
        })
    }

    fn learn(&mut self, stmt: &Stmt, introduced: &mut Vec<String>) {
        if let Some((name, binding)) = self.assigned(stmt) {
            introduced.push(name.clone());
            self.local.insert(name, binding);
        }
        for name in import_bindings(stmt) {
            if let Some(binding) = self.imported(&name) {
                introduced.push(name.clone());
                self.local.insert(name, binding);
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
        let in_class = self.in_class;
        // A method does not inherit the bindings of its class body.
        self.in_class |= matches!(stmt, Stmt::ClassDef(_));
        visitor::walk_stmt(self, stmt);
        self.in_class = in_class;
        self.statement = outer;
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Attribute(node) = expr {
            if self.alias_write(node, expr) || self.attribute(node, expr) {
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
            self.escape(bare, exact, kind, (expr, None));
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
