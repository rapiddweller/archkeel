// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Typed reads of the import machinery with a proven receiver (#2231, #2087, AD-1610).
//!
//! Three calls of `importlib` read and import nothing that an edge or a gap misses, when the
//! callee is proven the standard function and the argument is a text written in the source:
//!
//! - `importlib.util.find_spec("name")` with an undotted name: it looks the name up in the finders
//!   and imports no parent. A dotted name imports the package above it, so it keeps its gap.
//! - `importlib.resources.files("a.b")`: it imports `a.b` and the packages above it, as the literal
//!   import call of AD-472 does, so it is that edge.
//! - `importlib.metadata.version(...)` reads the metadata of a distribution and no module; it is in
//!   the inert names of `hazards_names.rs`.
//!
//! These forms apply to the files of the scan. A file outside the scan holds nothing only inside the
//! closed grammar of `outside_grammar.rs` (AD-1211), which has its own typed reads (AD-1610).
//!
//! The callee is proven when each import binding of its root name gives the same qualified origin
//! and the module binds the name nowhere else. Anything else is no typed read.

use std::collections::HashSet;

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprCall, ExprContext, Identifier, ModModule, Stmt};

use archkeel_facts::identity::is_identifier;

use crate::survey::binders::Binders;
use crate::survey::hazards::trojan_horse::Site;
use crate::survey::hazards_names::DYNAMIC;

#[cfg(test)]
#[path = "hazards_reads_tests.rs"]
mod tests;

/// What the walk knows about the typed reads of one module: the names bound once, and whether
/// `importlib` has plain bindings only. A star import can bind any name, so a module with one proves
/// no name. An outside file has no typed read here (AD-1211).
pub(super) struct Facts {
    pub(super) unique: HashSet<String>,
    pub(super) plain: bool,
    /// The module stores to an attribute that a typed read names: the callable may be replaced.
    written: bool,
}

impl Facts {
    pub(super) fn of(tree: &ModModule, binders: &Binders, outside: bool) -> Self {
        let none = outside || !binders.stars.is_empty();
        Self {
            unique: if none {
                HashSet::new()
            } else {
                binders.unique()
            },
            plain: !outside && plain_importlib(tree, binders),
            written: replaces_callable(tree),
        }
    }

    /// True when the name is bound once, or is `importlib` bound only by plain imports.
    pub(super) fn trusts(&self, name: &str) -> bool {
        !self.written && (self.unique.contains(name) || (self.plain && name == "importlib"))
    }
}

/// What a typed read gives the survey.
pub(super) enum Read {
    /// The call imports this module (and the packages above it): a literal import edge.
    Edge(String),
    /// The call reads and imports nothing.
    Nothing,
}

/// The qualified name of a callee that is a chain of attributes on a plain name: the origin of
/// the name, then the attributes. `None` when an origin differs or the name is not proven.
fn callee(
    call: &ExprCall,
    origins: &dyn Fn(&str) -> Vec<String>,
    trusted: &dyn Fn(&str) -> bool,
) -> Option<String> {
    let mut attributes: Vec<&str> = Vec::new();
    let mut base: &Expr = &call.func;
    while let Expr::Attribute(node) = base {
        attributes.push(Identifier::as_str(&node.attr));
        base = &node.value;
    }
    let Expr::Name(root) = base else {
        return None;
    };
    let root = root.id.as_str();
    let origins = origins(root);
    let first = origins.first()?;
    if !trusted(root) || origins.iter().any(|origin| origin != first) {
        return None;
    }
    attributes.reverse();
    Some(
        std::iter::once(first.as_str())
            .chain(attributes)
            .collect::<Vec<_>>()
            .join("."),
    )
}

/// The one text written in the source that a call hands to the callee, with no keyword.
fn only_text(call: &ExprCall) -> Option<&str> {
    let [Expr::StringLiteral(text)] = &*call.arguments.args else {
        return None;
    };
    (call.arguments.keywords.is_empty() && !text.value.is_implicit_concatenated())
        .then(|| text.value.to_str())
}

/// The typed read that `call` is, when its callee and its argument are proven.
pub(super) fn literal_read(
    call: &ExprCall,
    origins: &dyn Fn(&str) -> Vec<String>,
    trusted: &dyn Fn(&str) -> bool,
) -> Option<Read> {
    let text = only_text(call)?;
    match callee(call, origins, trusted)?.as_str() {
        "importlib.util.find_spec" if is_identifier(text) => Some(Read::Nothing),
        "importlib.resources.files" if text.split('.').all(is_identifier) => {
            Some(Read::Edge(text.to_owned()))
        }
        _ => None,
    }
}

/// True when the module stores to or deletes an attribute named like a part of a typed callee
/// (`importlib.resources.files = f`): the call may then import nothing, or something else.
fn replaces_callable(tree: &ModModule) -> bool {
    struct Stores(bool);
    impl<'a> Visitor<'a> for Stores {
        fn visit_expr(&mut self, expr: &'a Expr) {
            if let Expr::Attribute(node) = expr {
                let part = matches!(
                    Identifier::as_str(&node.attr),
                    "files" | "find_spec" | "resources" | "util"
                );
                self.0 |= part && !matches!(node.ctx, ExprContext::Load);
            }
            visitor::walk_expr(self, expr);
        }
    }
    let mut walk = Stores(false);
    walk.visit_body(&tree.body);
    walk.0
}

/// True when each binding of `importlib` in the module is a plain `import importlib` or
/// `import importlib.sub` (no alias): such a statement binds the module `importlib` and nothing
/// else, and imports no name that a use could hide.
pub(super) fn plain_importlib(tree: &ModModule, binders: &Binders) -> bool {
    fn plain(alias: &ruff_python_ast::Alias) -> bool {
        let name = alias.name.as_str();
        alias.asname.is_none() && (name == "importlib" || name.starts_with("importlib."))
    }
    #[derive(Default)]
    struct Count(usize);
    impl<'a> Visitor<'a> for Count {
        fn visit_stmt(&mut self, stmt: &'a Stmt) {
            if let Stmt::Import(node) = stmt {
                self.0 += node.names.iter().filter(|a| plain(a)).count();
            }
            visitor::walk_stmt(self, stmt);
        }
    }
    let mut count = Count::default();
    count.visit_body(&tree.body);
    count.0 > 0 && binders.stars.is_empty() && binders.count("importlib") == Some(count.0)
}

/// The module that a typed read imports: `files("a.b")` is the literal import edge of AD-472.
pub(super) fn edge(
    call: &ExprCall,
    origins: &dyn Fn(&str) -> Vec<String>,
    facts: &Facts,
) -> Option<String> {
    match literal_read(call, origins, &|id| facts.trusts(id))? {
        Read::Edge(target) => Some(target),
        Read::Nothing => None,
    }
}

/// True for a typed read that reads and imports nothing (`find_spec("name")` with an undotted name).
pub(super) fn silent(
    call: &ExprCall,
    origins: &dyn Fn(&str) -> Vec<String>,
    facts: &Facts,
) -> bool {
    matches!(
        literal_read(call, origins, &|id| facts.trusts(id)),
        Some(Read::Nothing)
    )
}

/// The names that a `from` import or an alias binds for a typed read: the two callables, and the
/// module `importlib.metadata`, whose inert reads are no site (`hazards_inert.rs`).
const BOUND: [&str; 3] = [
    "importlib.resources.files",
    "importlib.util.find_spec",
    "importlib.metadata",
];

/// Mark the import statements that a typed read makes redundant (AD-1610). `import importlib.sub`
/// binds `importlib`, and each use of the name is read; a `from importlib.resources import files`
/// (or `find_spec`, or the module `importlib.metadata`) binds a name whose other uses are each a
/// site of the same name, so a name with no other site has only typed reads. Such a statement is
/// no site when no other module takes its binding (`taken::dropped`, decided by the survey): a
/// module that takes the binding reads it as a plain name that no walk of its own knows as a
/// hazard, so the statement stays its site then.
pub(super) fn mark(found: &mut [Site], facts: &Facts) {
    for qualified in BOUND {
        let count = found.iter().filter(|s| s.detail == qualified).count();
        for site in found.iter_mut().filter(|s| s.detail == qualified) {
            let own = site
                .binding
                .as_ref()
                .is_some_and(|n| facts.unique.contains(n));
            site.typed = count == 1 && own;
        }
    }
    for site in found.iter_mut() {
        let module =
            site.detail.starts_with("importlib.") && site.binding.as_deref() == Some("importlib");
        site.typed |= module && facts.plain && site.kind == DYNAMIC;
    }
}
