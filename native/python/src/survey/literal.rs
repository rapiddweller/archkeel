// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The proof that a call imports one literal module (AD-472).
//!
//! The module must bind a loader name only by imports of the same function or its module.
//! The scan must see no replacement of the loader. A module that accesses its namespace
//! proves nothing. Only the call gets an edge; other references keep their gaps.

use std::collections::{BTreeMap, HashMap};

use archkeel_facts::identity::{evidence_id, is_identifier};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprCall, ModModule, Stmt, StmtFunctionDef};
use ruff_text_size::TextRange;

use super::binders::Binders;
use crate::module::Module;

/// A written target of a runtime load. A finite table can name targets without a fixed call.
#[derive(Clone)]
pub(super) struct Load {
    pub range: TextRange,
    pub target: String,
    pub fixed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Loader {
    ImportModule,
    DunderImport,
}

impl Loader {
    pub(super) const ALL: [Self; 2] = [Self::ImportModule, Self::DunderImport];

    pub(super) fn module(self) -> &'static str {
        match self {
            Self::ImportModule => "importlib",
            Self::DunderImport => "builtins",
        }
    }

    pub(super) fn member(self) -> &'static str {
        match self {
            Self::ImportModule => "import_module",
            Self::DunderImport => "__import__",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Binding {
    Module(Loader),
    Member(Loader),
}

/// What one module proves about the names of the two import functions.
#[derive(Default)]
pub(super) struct Proof {
    bindings: HashMap<String, Binding>,
    dunder: bool,
    local: HashMap<*const ExprCall, String>,
}

impl Proof {
    pub(super) fn without_replacements(mut self, replaced: &[Loader]) -> Self {
        self.bindings.retain(|_, binding| match binding {
            Binding::Module(loader) | Binding::Member(loader) => !replaced.contains(loader),
        });
        self.dunder &= !replaced.contains(&Loader::DunderImport);
        self
    }

    fn loader(&self, function: &Expr) -> Option<Loader> {
        match function {
            Expr::Name(node) => match self.bindings.get(node.id.as_str()) {
                Some(Binding::Member(loader)) => Some(*loader),
                _ => (self.dunder && node.id.as_str() == Loader::DunderImport.member())
                    .then_some(Loader::DunderImport),
            },
            Expr::Attribute(node) => {
                let Expr::Name(base) = &*node.value else {
                    return None;
                };
                match self.bindings.get(base.id.as_str()) {
                    Some(Binding::Module(loader)) if node.attr.as_str() == loader.member() => {
                        Some(*loader)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The proof of a module from its binding counts (`binders.rs`).
    pub(super) fn of(tree: &ModModule, binders: &Binders) -> Self {
        let mut walk = Walk::default();
        walk.visit_body(&tree.body);
        if walk.namespace {
            return Proof::default();
        }
        Proof {
            bindings: walk
                .bindings
                .into_iter()
                .filter_map(|((name, binding), count)| {
                    (binders.count(&name) == Some(count)).then_some((name, binding))
                })
                .collect(),
            dunder: binders.count(Loader::DunderImport.member()) == Some(0),
            local: HashMap::new(),
        }
    }

    /// The module that a call imports, when the proof covers its function and its argument.
    pub(super) fn target(&self, call: &ExprCall) -> Option<String> {
        let loader = self.loader(&call.func)?;
        match (
            call.arguments.args.as_ref(),
            call.arguments.keywords.as_ref(),
        ) {
            ([arg @ Expr::StringLiteral(_)], []) => member(arg),
            ([Expr::Name(_)], []) => HashMap::get(&self.local, &std::ptr::from_ref(call)).cloned(),
            ([name, package], []) if loader == Loader::ImportModule => relative(name, package),
            ([name], [keyword])
                if loader == Loader::ImportModule
                    && keyword
                        .arg
                        .as_ref()
                        .is_some_and(|arg| arg.as_str() == "package") =>
            {
                relative(name, &keyword.value)
            }
            _ => None,
        }
    }

    pub(super) fn prove_local(&mut self, tree: &ModModule, loader_unchanged: bool) {
        if !loader_unchanged {
            return;
        }
        let after_import = tree.body.iter().skip_while(
            |stmt| !matches!(stmt, Stmt::Import(node) if node.names.iter().any(plain_alias)),
        );
        self.local = after_import
            .filter_map(|stmt| match stmt {
                Stmt::FunctionDef(def) if !def.is_async => self.local_target(def),
                _ => None,
            })
            .collect();
    }

    fn local_target(&self, def: &StmtFunctionDef) -> Option<(*const ExprCall, String)> {
        // No statement can run between the local store and the load of the argument.
        let [Stmt::Assign(assign), Stmt::Return(ret)] = def.body.as_slice() else {
            return None;
        };
        let [Expr::Name(binding)] = assign.targets.as_slice() else {
            return None;
        };
        let Expr::Call(call) = ret.value.as_deref()? else {
            return None;
        };
        let [Expr::Name(arg)] = &*call.arguments.args else {
            return None;
        };
        if binding.id != arg.id
            || self.loader(&call.func) != Some(Loader::ImportModule)
            || !call.arguments.keywords.is_empty()
        {
            return None;
        }
        Some((std::ptr::from_ref(call), member(&assign.value)?))
    }
}

fn plain_alias(alias: &ruff_python_ast::Alias) -> bool {
    alias.asname.is_none() && alias.name.as_str() == "importlib"
}

/// The number of plain `import importlib` statements of a module.
pub(super) fn plain_importlib(tree: &ModModule) -> usize {
    let mut walk = Walk::default();
    walk.visit_body(&tree.body);
    walk.plain
}

/// The plain `import importlib` statements and the calls that read or write a namespace.
#[derive(Default)]
struct Walk {
    plain: usize,
    namespace: bool,
    bindings: HashMap<(String, Binding), usize>,
}

impl<'a> Visitor<'a> for Walk {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        for loader in Loader::ALL {
            let (names, binding, original) = match stmt {
                Stmt::Import(node) => (&node.names, Binding::Module(loader), loader.module()),
                Stmt::ImportFrom(node)
                    if node.level == 0
                        && node
                            .module
                            .as_ref()
                            .is_some_and(|name| name.as_str() == loader.module()) =>
                {
                    (&node.names, Binding::Member(loader), loader.member())
                }
                _ => continue,
            };
            for alias in names.iter().filter(|alias| alias.name.as_str() == original) {
                let local = alias.asname.as_ref().map_or(original, |name| name.as_str());
                *self
                    .bindings
                    .entry((local.to_owned(), binding))
                    .or_default() += 1;
                self.plain +=
                    usize::from(matches!(binding, Binding::Module(_)) && plain_alias(alias));
            }
        }
        visitor::walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        self.namespace |= matches!(expr, Expr::Name(node)
            if matches!(node.id.as_str(), "globals" | "vars" | "locals"));
        visitor::walk_expr(self, expr);
    }
}

/// A stable direct assignment supplies its written immutable tuple, not its callers.
pub(super) fn literal_tuples(
    module: &Module,
    stable: &[String],
) -> BTreeMap<String, (u32, Vec<String>)> {
    module
        .tree
        .body
        .iter()
        .filter_map(|stmt| tuple_binding(module, stable, stmt))
        .collect()
}

fn tuple_binding(
    module: &Module,
    stable: &[String],
    stmt: &Stmt,
) -> Option<(String, (u32, Vec<String>))> {
    let Stmt::Assign(node) = stmt else {
        return None;
    };
    let ([Expr::Name(name)], Expr::Tuple(tuple)) = (node.targets.as_slice(), node.value.as_ref())
    else {
        return None;
    };
    let name = name.id.as_str();
    stable
        .binary_search_by(|item| String::as_str(item).cmp(name))
        .ok()?;
    let members = tuple.elts.iter().map(member).collect::<Option<Vec<_>>>()?;
    let line = u32::try_from(module.location(stmt).line).ok()?;
    (!Vec::is_empty(&members)).then(|| (name.to_owned(), (line, members)))
}

fn member(expr: &Expr) -> Option<String> {
    let text = string(expr)?;
    text.split('.').all(is_identifier).then(|| text.to_owned())
}

pub(super) fn string(expr: &Expr) -> Option<&str> {
    let Expr::StringLiteral(literal) = expr else {
        return None;
    };
    (!literal.value.is_implicit_concatenated()).then(|| literal.value.to_str())
}

fn relative(name: &Expr, package: &Expr) -> Option<String> {
    let name = string(name)?;
    if !name.starts_with('.') {
        return None;
    }
    let target = resolve_relative(name, &member(package)?)?;
    target.split('.').all(is_identifier).then_some(target)
}

/// `importlib.util.resolve_name` for a relative name and a package.
pub(super) fn resolve_relative(name: &str, package: &str) -> Option<String> {
    let rest = name.trim_start_matches('.');
    let level = name.len() - rest.len();
    if package.matches('.').count() + 1 < level {
        return None;
    }
    let base = package.rsplitn(level, '.').last()?;
    Some(if rest.is_empty() {
        base.to_owned()
    } else {
        format!("{base}.{rest}")
    })
}

/// Cite the same callee position as the unresolved loader gap.
pub(super) fn loader_calls(module: &Module, binders: &Binders) -> BTreeMap<String, String> {
    if binders.count("importlib").unwrap_or(0) == 0 {
        return BTreeMap::new();
    }
    let mut walk = Calls {
        module,
        proof: Proof::of(&module.tree, binders),
        found: BTreeMap::new(),
    };
    walk.visit_body(&module.tree.body);
    walk.found
}

struct Calls<'m> {
    module: &'m Module,
    proof: Proof,
    found: BTreeMap<String, String>,
}

impl<'a> Visitor<'a> for Calls<'_> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Call(call) = expr {
            self.record(expr, call);
        }
        visitor::walk_expr(self, expr);
    }
}

impl Calls<'_> {
    fn record(&mut self, expr: &Expr, call: &ExprCall) {
        if self.proof.loader(&call.func) != Some(Loader::ImportModule)
            || !call.arguments.keywords.is_empty()
            || !matches!(&*call.arguments.args, [Expr::Name(_) | Expr::FString(_)])
        {
            return;
        }
        let Some(text) = self.module.source_of(expr) else {
            return;
        };
        let at = self.module.location(&*call.func);
        let id = evidence_id(&self.module.rel, at.line, at.end_line, at.column);
        BTreeMap::insert(&mut self.found, id, text.to_owned());
    }
}

#[cfg(test)]
#[path = "literal_tests.rs"]
mod tests;
