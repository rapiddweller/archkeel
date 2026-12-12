// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Comprehension target scope for the import hazard survey, and the sites of an access by a name
//! that the scan cannot read (AD-1053, AD-1058, #1967).
//!
//! `getattr(x, name)`, `setattr(x, name, v)` and `x.__getattribute__(name)` give any attribute of
//! `x`, such as `__code__`, `__globals__` or `__builtins__`, when `name` is no literal. A place
//! that does this is a trojan horse: a place that can load code the scan does not see. It is not a
//! claim of malice. The site is a `dynamic_import` gap, and a contract can declare it by its name.
//!
//! A read with a plain literal name can be harmless. A name supplied through a local assignment
//! stays open (AD-2260 rules 6 and 10).
//!
//! These forms are sites: a call of the builtin `getattr`, `setattr`, `delattr` or `vars`, or of a
//! method `__getattribute__`, `__setattr__` or `__delattr__`, with an unproven name; each call of
//! `attrgetter`, `methodcaller`, `getmembers`, `getmembers_static`, `getattr_static`,
//! `get_referents` or `get_referrers`; each import of one of these names (an alias hides the use);
//! each reference to one of them that is no direct call (`g = getattr`, `map(getattr, xs)`);
//! `x.__dict__` and `vars(x)`, except directly subscripted with a literal key. The builtin must
//! not be shadowed in the module.

use std::collections::{HashMap, HashSet};

use ruff_python_ast::name::Name;

use super::trojan_horse::Site;
use crate::survey::binders::Binders;
use crate::survey::hazards_names::{attribute_trojan_horse, module_hazard, DYNAMIC, RUNTIME};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Comprehension, Expr, ExprCall, ExprContext, Identifier, ModModule, Stmt};
use ruff_text_size::{Ranged, TextRange};

/// The first generator, later generators, local names and result expressions.
type Parts<'a> = (
    &'a Comprehension,
    &'a [Comprehension],
    HashSet<String>,
    Vec<&'a Expr>,
);

/// The comprehension parts and its local targets; the first iterable has the enclosing scope.
pub(super) fn parts(expr: &Expr) -> Option<Parts<'_>> {
    let generators: &[Comprehension] = match expr {
        Expr::Generator(node) => &node.generators,
        Expr::DictComp(node) => &node.generators,
        Expr::SetComp(node) => &node.generators,
        Expr::ListComp(node) => &node.generators,
        _ => return None,
    };
    let (first, rest) = generators.split_first()?;
    let mut targets = Targets::default();
    for generator in generators {
        targets.visit_expr(&generator.target);
    }
    let mut values = Vec::new();
    match expr {
        Expr::Generator(node) => values.push(node.elt.as_ref()),
        Expr::DictComp(node) => {
            values.extend(node.key.as_deref());
            values.push(node.value.as_ref());
        }
        Expr::SetComp(node) => values.push(node.elt.as_ref()),
        Expr::ListComp(node) => values.push(node.elt.as_ref()),
        _ => return None,
    }
    Some((first, rest, targets.0, values))
}

#[derive(Default)]
struct Targets(HashSet<String>);

impl<'a> Visitor<'a> for Targets {
    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Name(name) = expr {
            if name.ctx == ExprContext::Store {
                self.0.insert(name.id.to_string());
            }
        }
        visitor::walk_expr(self, expr);
    }
}

/// The proofs of the module and the sites found so far.
struct Trojans<'n> {
    /// The attributes that a call or a longer chain reads further: they are no value (AD-1152).
    bases: HashSet<TextRange>,
    reexports: &'n HashMap<String, Vec<String>>,
    imports: &'n HashMap<String, Vec<String>>,
    binders: &'n Binders,
    statement: Option<TextRange>,
    item: super::super::statement::ItemPath,
    found: Vec<Site>,
}

/// The sites of the module that read or write attributes by name.
pub(in crate::survey) fn trojans(
    (tree, module): (&ModModule, &str),
    binders: &Binders,
    reexports: &HashMap<String, Vec<String>>,
    imports: &HashMap<String, Vec<String>>,
) -> Vec<Site> {
    // The premise of the run: code outside the scan roots writes no binding of the scan (AD-1053).
    // The name of such a file starts with `<`, which no module of the scan can (`outside.rs`).
    if module.starts_with('<') {
        return Vec::new();
    }
    let mut walk = Trojans {
        bases: HashSet::new(),
        reexports,
        imports,
        binders,
        statement: None,
        item: Default::default(),
        found: Vec::new(),
    };
    walk.visit_body(&tree.body);
    walk.found
}

/// The access forms that write or delete an attribute.
const WRITING: [&str; 4] = ["setattr", "delattr", "__setattr__", "__delattr__"];

/// The builtins that read, write or list attributes by a name (`vars` lists them).
const BUILTIN_ACCESS: [&str; 4] = ["getattr", "setattr", "delattr", "vars"];
const STATIC_READ: &str = "getattr_static";
/// The functions of the standard library that read attributes by a name that the scan does not
/// follow, or hand out every attribute of a value, a code object among them.
const LIBRARY_ACCESS: [&str; 7] = [
    "attrgetter",
    "methodcaller",
    "getmembers",
    "getmembers_static",
    STATIC_READ,
    "get_referents",
    "get_referrers",
];
/// The methods that read or write an attribute of any value.
const METHOD_ACCESS: [&str; 5] = [
    "__getattribute__",
    "__setattr__",
    "__delattr__",
    "setattr",
    "delattr",
];

/// The dunder names that hand out no reflection: a read of one gives a text or a list of texts.
const PLAIN_DUNDER: [&str; 7] = [
    "__name__",
    "__doc__",
    "__file__",
    "__version__",
    "__all__",
    "__module__",
    "__qualname__",
];

/// True when reading the attribute `name` by a literal still hands out reflection that no other
/// rule reads (AD-1058): a dunder name but `PLAIN_DUNDER` (`__dict__`, `__getattribute__`,
/// `__class__`, `__init__`, ...) and the name of an access form. The names of
/// `TROJAN_HORSE_STRINGS` (`__globals__`, `f_builtins`) and the trojan horse attributes have their
/// own hazard, so they are no second site.
pub(super) fn reflective(name: &str) -> bool {
    let dunder = name.len() > 4 && name.starts_with("__") && name.ends_with("__");
    let own = crate::survey::hazards_names::TROJAN_HORSE_STRINGS.contains(&name)
        || crate::survey::hazards_names::attribute_trojan_horse(&[name], 0);
    let access = BUILTIN_ACCESS
        .iter()
        .chain(&LIBRARY_ACCESS)
        .chain(&METHOD_ACCESS)
        .any(|each| *each == name);
    // A write of a literal dunder (`setattr(C, '__call__', f)`, `C.__call__ = f`) changes what a later plain
    // call, access or construction runs: it is a site like a read (AD-1058, #1979).
    (dunder && !PLAIN_DUNDER.contains(&name) && !own) || access
}

/// True when the attribute that a store or a delete names is a literal dunder that a site reads (#1979).
fn written(node: &ruff_python_ast::ExprAttribute) -> bool {
    reflective(Identifier::as_str(&node.attr))
}

/// `vars(x)` or `x.__dict__`: the dictionary of the attributes of any value.
fn dict_view(expr: &Expr) -> bool {
    match expr {
        Expr::Attribute(node) => Identifier::as_str(&node.attr) == "__dict__",
        Expr::Call(call) => matches!(&*call.func, Expr::Name(n) if Name::as_str(&n.id) == "vars"),
        _ => false,
    }
}

impl Trojans<'_> {
    fn record(&mut self, kind: &str, range: TextRange) {
        let statement = self.statement.unwrap_or(range);
        self.found.push(Site::plain(
            if WRITING.contains(&kind) || kind == STATIC_READ {
                RUNTIME
            } else {
                DYNAMIC
            },
            kind,
            range,
            statement,
            self.item.snapshot(),
        ));
    }

    /// A literal key that names a re-exported module (`getattr(util, 'cp')`, `vars(util)['cp']`):
    /// the read hands the module on as a value (AD-1152).
    fn named(&self, key: &Expr) -> bool {
        matches!(key, Expr::StringLiteral(text) if self.reexports.contains_key(text.value.to_str()))
    }

    /// `vars(m)` and `m.__dict__` of a name that an import binds to a module with hazard names.
    fn module_value(&self, view: &Expr) -> bool {
        let base = match view {
            Expr::Attribute(node) => &*node.value,
            Expr::Call(call) => call.arguments.args.first().unwrap_or(view),
            _ => return false,
        };
        let Expr::Name(name) = base else { return false };
        let origins = self.imports.get(Name::as_str(&name.id));
        origins.is_some_and(|all| all.iter().any(|origin| module_hazard(origin).is_some()))
    }

    /// The access form that `expr` names: a visible builtin, a function of the library, or a
    /// method that reads or writes an attribute of any value.
    fn form(&self, expr: &Expr) -> Option<&'static str> {
        let (name, local) = match expr {
            Expr::Name(node) => (Name::as_str(&node.id), true),
            Expr::Attribute(node) => (Identifier::as_str(&node.attr), false),
            _ => return None,
        };
        let found = |list: &'static [&'static str]| list.iter().find(|each| **each == name);
        let builtin =
            found(&BUILTIN_ACCESS).filter(|_| local && self.binders.builtin_visible(name));
        let library = found(&LIBRARY_ACCESS);
        builtin
            .or(library)
            .or(found(&METHOD_ACCESS).filter(|_| !local))
            .copied()
    }

    /// The call that reads an attribute by a computed name: its form, its receiver and its name.
    /// A form that has no receiver to prove gives the callee for both.
    fn computed<'c>(&self, call: &'c ExprCall) -> Option<(&'static str, &'c Expr, &'c Expr)> {
        let args: &[Expr] = &call.arguments.args;
        let callee: &Expr = &call.func;
        let kind = self.form(callee)?;
        // `x.m(name)` has the receiver `x`; `C.m(x, name)` and `getattr(x, name)` have `x`.
        let bound = match kind {
            "__getattribute__" | "__delattr__" => 1,
            "__setattr__" => 2,
            "getattr" | "setattr" | "delattr" => 0,
            "vars" => return Some((kind, callee, callee)),
            _ => return Some((kind, callee, callee)),
        };
        match (callee, args) {
            (Expr::Attribute(node), [name, ..]) if args.len() == bound => {
                Some((kind, &*node.value, name))
            }
            (_, [receiver, name, ..]) if args.len() > bound => Some((kind, receiver, name)),
            _ => Some((kind, callee, callee)),
        }
    }
}

fn plain_literal(name: &Expr) -> bool {
    matches!(name, Expr::StringLiteral(text) if !reflective(text.value.to_str()))
}

impl<'a> Trojans<'_> {
    /// A call of an access form: its site, if any. The callee is read here, so only its base and
    /// its arguments are visited; the result is true when the call was one.
    fn access_call(&mut self, call: &'a ExprCall) -> bool {
        let site = self.computed(call);
        // A write by a literal name still writes an attribute of a value that the scan cannot
        // read (a package, say): it is a window at its site (AD-2260 rules 6 and 10).
        let site = site.filter(|(kind, _, name)| {
            !plain_literal(name) || WRITING.contains(kind) || self.named(name)
        });
        if let Some((kind, _, _)) = site {
            self.record(kind, call.range());
        }
        if self.form(&call.func).is_none() {
            return false;
        }
        if let Expr::Attribute(node) = &*call.func {
            self.visit_expr(&node.value);
        }
        for arg in &call.arguments.args {
            self.visit_expr(arg);
        }
        for key in &call.arguments.keywords {
            self.visit_expr(&key.value);
        }
        true
    }
}

impl<'a> Visitor<'a> for Trojans<'_> {
    fn visit_pattern(&mut self, pattern: &'a ruff_python_ast::Pattern) {
        if let ruff_python_ast::Pattern::MatchClass(node) = pattern {
            let namespace = |name| attribute_trojan_horse(&[name], 0) || name == "__dict__";
            for keyword in node
                .arguments
                .keywords
                .iter()
                .filter(|k| namespace(k.attr.as_str()))
            {
                self.record(keyword.attr.as_str(), keyword.attr.range());
            }
        }
        visitor::walk_pattern(self, pattern);
    }

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        let enclosing = self.statement.replace(stmt.range());
        let entered = self.item.enter(stmt);
        if let Stmt::ImportFrom(node) = stmt {
            // `from inspect import getmembers as gm`: the alias hides each later use.
            let named = node
                .names
                .iter()
                .filter(|alias| LIBRARY_ACCESS.contains(&Identifier::as_str(&alias.name)));
            for alias in named {
                self.record("getattr_value", alias.range());
            }
        }
        visitor::walk_stmt(self, stmt);
        if entered {
            self.item.leave();
        }
        self.statement = enclosing;
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        let further = match expr {
            Expr::Call(call) => Some(&*call.func),
            Expr::Attribute(node) => Some(&*node.value),
            _ => None,
        };
        self.bases.extend(
            further
                .filter(|inner| matches!(inner, Expr::Attribute(_)))
                .map(Ranged::range),
        );
        // A re-exported module that is read as a value flows on unseen: `cp = util.cp`.
        if matches!(expr, Expr::Attribute(node) if node.ctx == ExprContext::Load && self.reexports.contains_key(node.attr.as_str()))
            && !self.bases.contains(&expr.range())
        {
            self.record("module_value", expr.range());
        }
        match expr {
            Expr::Call(call) if self.access_call(call) => return,
            // `x.__dict__` and `vars(x)` hand out the dictionary of the attributes of any value: a
            // key that the scan cannot read reaches `__builtins__` and `__code__`. Only a direct
            // subscript with a literal key is no site; `d = vars(m)` is one (AD-1058).
            Expr::Subscript(node) if dict_view(&node.value) => {
                if node.ctx != ExprContext::Load
                    || !plain_literal(&node.slice)
                    || self.module_value(&node.value)
                    || (node.ctx == ExprContext::Load && self.named(&node.slice))
                {
                    self.record("__dict__", node.range());
                }
                match &*node.value {
                    Expr::Attribute(inner) => self.visit_expr(&inner.value),
                    Expr::Call(inner) => {
                        inner.arguments.args.iter().for_each(|a| self.visit_expr(a))
                    }
                    _ => {}
                }
                return self.visit_expr(&node.slice);
            }
            Expr::Attribute(node) if Identifier::as_str(&node.attr) == "__dict__" => {
                self.record("__dict__", expr.range());
            }
            // `K.__call__ = f` and `del K.__call__` write a literal dunder: the same site as `setattr`.
            Expr::Attribute(node) if node.ctx != ExprContext::Load && written(node) => {
                let kind = if node.ctx == ExprContext::Del {
                    "delattr"
                } else {
                    "setattr"
                };
                self.record(kind, expr.range());
            }
            // A form that is no callee is a call that the scan does not follow: `g = getattr`,
            // `map(getattr, ...)`, `partial(getattr, f)`, `ga = f.__getattribute__` (AD-1058).
            Expr::Name(_) | Expr::Attribute(_) if self.form(expr).is_some() => {
                self.record("getattr_value", expr.range());
            }
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }
}
