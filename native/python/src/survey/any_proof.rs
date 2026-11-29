// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The modules whose annotations the survey cannot prove to hold no `Any` (AD-1650).
//!
//! A name in an annotation is `typing.Any` only when its binding chain ends there. The proof follows
//! each name of an annotation to its one binder: a builtin, a class or an assignment of this module,
//! or an import. An import of a scanned module is followed into that module; an import of a module
//! outside the scan (the standard library or a package) is no `Any` when the imported symbol is not
//! named `Any`. That last step is a limit: a package can export `typing.Any` under another name.
//! A module with a form that this proof does not read (a call, a name bound twice, a star import,
//! a string that does not parse, a subscript of a class that the survey cannot name) is returned,
//! and the survey records an `unseen_form` for it.

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::ImportData;
use archkeel_facts::ids::ModuleName;
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Alias, Expr, Operator, Stmt};

use super::binders::Binders;
use super::class_writes::ClassWrites;
use super::typing_count::type_comment;
use crate::module::Module;

/// What one import statement binds: the target module and the symbol, none for a module import.
type Bound<'a> = (&'a str, Option<&'a str>);

/// One module as the proof reads it.
struct Source<'a> {
    module: &'a Module,
    binders: &'a Binders,
    imports: HashMap<&'a str, Bound<'a>>,
    classes: HashSet<&'a str>,
    assigns: HashMap<&'a str, &'a Expr>,
}

struct Proof<'a> {
    sources: HashMap<&'a str, Source<'a>>,
    writes: &'a ClassWrites,
    stdlib: &'a HashSet<&'a str>,
    /// The names that the proof is judging: a name that leads back to itself holds no `Any` of its own.
    visiting: std::cell::RefCell<HashSet<(String, String)>>,
}

/// The modules of `modules` whose annotations hold a form that is not proven to be no `Any`.
pub(super) fn unproven(
    (modules, binders): (&[Module], &[Binders]),
    (imports, stdlib): (&[Record<ImportFact>], &HashSet<&str>),
    writes: &ClassWrites,
    comments: impl Fn(&str) -> Vec<std::ops::Range<usize>>,
) -> HashSet<String> {
    let mut bound = bound_imports(imports);
    let sources = modules
        .iter()
        .zip(binders)
        .map(|(module, binders)| {
            let imports = bound.remove(module.name.as_str()).unwrap_or_default();
            (module.name.as_str(), Source::of(module, binders, imports))
        })
        .collect();
    let proof = Proof {
        sources,
        writes,
        stdlib,
        visiting: std::cell::RefCell::default(),
    };
    proof
        .sources
        .values()
        .filter(|source| {
            let text = Module::text(source.module);
            let mut walk = Walk {
                proof: &proof,
                source,
                complete: true,
            };
            walk.visit_body(&source.module.tree.body);
            !(walk.complete
                && Binders::count(source.binders, "__getattr__") == Some(0)
                && !comments(text)
                    .into_iter()
                    .any(|range| type_comment(&text[range])))
        })
        .map(|source| source.module.name.clone())
        .collect()
}

/// The names that the module-level imports of each module bind.
fn bound_imports(imports: &[Record<ImportFact>]) -> HashMap<&str, HashMap<&str, Bound<'_>>> {
    let mut bound: HashMap<&str, HashMap<&str, Bound<'_>>> = HashMap::new();
    for record in imports {
        let data: &ImportData = ImportFact::data(&record.data);
        if let (true, Some(name)) = (data.module_level_import, data.binding.as_deref()) {
            bound
                .entry(ModuleName::as_str(&data.source_module))
                .or_default()
                .insert(
                    name,
                    (
                        ModuleName::as_str(&data.target_module),
                        data.symbol.as_deref(),
                    ),
                );
        }
    }
    bound
}

/// The names of each module that stand for `typing.Any` through the modules of the scan (AD-1650):
/// `JSON = Any`, `JSON: TypeAlias = Any`, `type JSON = Any`, `from typing import Any as A`, and
/// each import or attribute of such a name, along the static chain to its one definition. A chain
/// that the proof cannot follow exactly (a name bound twice, a conditional alias) adds nothing: the
/// module that uses it is unproven.
pub(super) fn any_names(
    (modules, binders): (&[Module], &[Binders]),
    imports: &[Record<ImportFact>],
) -> HashMap<String, HashSet<String>> {
    let mut bound = bound_imports(imports);
    let sources: Vec<Source<'_>> = modules
        .iter()
        .zip(binders)
        .map(|(module, binders)| {
            let imports = bound.remove(module.name.as_str()).unwrap_or_default();
            Source::of(module, binders, imports)
        })
        .collect();
    let mut names: HashMap<&str, HashSet<String>> = HashMap::new();
    loop {
        let mut grown = false;
        for source in &sources {
            let found = alias_names(source, &names);
            let mine = names.entry(source.module.name.as_str()).or_default();
            for name in found {
                grown |= mine.insert(name);
            }
        }
        if !grown {
            return names
                .into_iter()
                .map(|(module, set)| (module.to_owned(), set))
                .collect();
        }
    }
}

/// The names of one module that stand for `Any`, given those of the other modules.
fn alias_names(source: &Source<'_>, names: &HashMap<&str, HashSet<String>>) -> Vec<String> {
    let known = |module: &str, name: &str| names.get(module).is_some_and(|set| set.contains(name));
    let once = |name: &str| Binders::count(source.binders, name) == Some(1);
    let mut found = Vec::new();
    for (&name, &(target, symbol)) in &source.imports {
        if !once(name) {
            continue;
        }
        match symbol {
            Some("Any") if target == "typing" && name != "Any" => found.push(name.to_owned()),
            Some(symbol) if known(target, symbol) => found.push(name.to_owned()),
            None => {
                let others = names.get(target).into_iter().flatten();
                found.extend(others.map(|other| format!("{name}.{other}")));
            }
            _ => {}
        }
    }
    let is_any = |value: &Expr| match value {
        Expr::Name(node) => {
            let id = node.id.as_str();
            let typing_any = source.imports.get(id) == Some(&("typing", Some("Any")));
            (typing_any && once(id))
                || names
                    .get(source.module.name.as_str())
                    .is_some_and(|set| set.contains(id))
                || found.iter().any(|name| name == id)
        }
        Expr::Attribute(node) => match &*node.value {
            Expr::Name(base) => match source.imports.get(base.id.as_str()) {
                Some(&(target, None)) if once(base.id.as_str()) => {
                    (target == "typing" && node.attr.as_str() == "Any")
                        || known(target, node.attr.as_str())
                }
                _ => false,
            },
            _ => false,
        },
        _ => false,
    };
    let mut aliases: Vec<String> = source
        .assigns
        .iter()
        .filter(|(_, value)| is_any(value))
        .map(|(name, _)| (*name).to_owned())
        .collect();
    for stmt in &source.module.tree.body {
        if let Stmt::TypeAlias(node) = stmt {
            if let Expr::Name(name) = &*node.name {
                if once(name.id.as_str()) && is_any(&node.value) {
                    aliases.push(name.id.to_string());
                }
            }
        }
    }
    found.extend(aliases);
    found
}

impl<'a> Source<'a> {
    fn of(module: &'a Module, binders: &'a Binders, imports: HashMap<&'a str, Bound<'a>>) -> Self {
        let body = &module.tree.body;
        let once = |name: &str| binders.count(name) == Some(1);
        let classes = body
            .iter()
            .filter_map(|stmt| match stmt {
                Stmt::ClassDef(class) if once(class.name.as_str()) => Some(class.name.as_str()),
                _ => None,
            })
            .collect();
        let assigns = body
            .iter()
            .filter_map(|stmt| match stmt {
                Stmt::Assign(node) => match node.targets.as_slice() {
                    [Expr::Name(name)] if once(name.id.as_str()) => {
                        Some((name.id.as_str(), &*node.value))
                    }
                    _ => None,
                },
                Stmt::AnnAssign(node) => match (&*node.target, node.value.as_deref()) {
                    (Expr::Name(name), Some(value)) if once(name.id.as_str()) => {
                        Some((name.id.as_str(), value))
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect();
        Self {
            module,
            binders,
            imports,
            classes,
            assigns,
        }
    }
}

/// The builtin names that are classes: none of them is `typing.Any`.
const BUILTIN_TYPES: [&str; 17] = [
    "bool",
    "bytearray",
    "bytes",
    "complex",
    "dict",
    "float",
    "frozenset",
    "int",
    "list",
    "memoryview",
    "object",
    "range",
    "set",
    "slice",
    "str",
    "tuple",
    "type",
];
/// The builtin exception classes that an annotation names.
const BUILTIN_EXCEPTIONS: [&str; 24] = [
    "ArithmeticError",
    "AssertionError",
    "AttributeError",
    "BaseException",
    "EOFError",
    "Exception",
    "FileNotFoundError",
    "ImportError",
    "IndexError",
    "KeyError",
    "LookupError",
    "NameError",
    "NotImplementedError",
    "OSError",
    "OverflowError",
    "PermissionError",
    "RuntimeError",
    "StopIteration",
    "TimeoutError",
    "TypeError",
    "UnicodeError",
    "ValueError",
    "Warning",
    "ZeroDivisionError",
];
/// The builtin classes that take a subscript: their `__class_getitem__` is the generic alias.
const BUILTIN_GENERICS: [&str; 6] = ["dict", "frozenset", "list", "set", "tuple", "type"];

impl Proof<'_> {
    fn outside_is_no_any(&self, module: &str, symbol: &str) -> bool {
        let top = module.split('.').next().unwrap_or(module);
        symbol != "Any" && symbol != "*" && !ClassWrites::shadows(self.writes, top)
    }

    /// Whether the module name is a standard module that the survey can trust to subscript.
    fn stdlib(&self, module: &str) -> bool {
        let top = module.split('.').next().unwrap_or(module);
        (self.stdlib.contains(top) || matches!(top, "typing" | "typing_extensions"))
            && !ClassWrites::shadows(self.writes, top)
    }

    fn name(&self, source: &Source<'_>, name: &str, hops: usize) -> bool {
        // Python injects dunder names and can bind a mangled spelling in a class.
        if hops > 32
            || name == "Any"
            || name.contains("__")
            || ClassWrites::change_of(self.writes, name).is_some()
        {
            return false;
        }
        let builtin = BUILTIN_TYPES.contains(&name) || BUILTIN_EXCEPTIONS.contains(&name);
        if builtin && Binders::builtin_visible(source.binders, name) {
            return true;
        }
        if Binders::count(source.binders, name) != Some(1) {
            return false;
        }
        if let Some(&(target, symbol)) = source.imports.get(name) {
            let Some(symbol) = symbol else {
                return false;
            };
            return match self.sources.get(target) {
                Some(next) => self.name(next, symbol, hops + 1),
                None => self.outside_is_no_any(target, symbol),
            };
        }
        if source.classes.contains(name) {
            return true;
        }
        let Some(value) = source.assigns.get(name) else {
            return false;
        };
        let key = (source.module.name.clone(), name.to_owned());
        if !self.visiting.borrow_mut().insert(key.clone()) {
            return true;
        }
        let found = self.alias(source, value, hops + 1);
        self.visiting.borrow_mut().remove(&key);
        found
    }

    /// The value of a module-level assignment that a name stands for in an annotation.
    fn alias(&self, source: &Source<'_>, value: &Expr, hops: usize) -> bool {
        match value {
            // `T = TypeVar("T")`: the call of a typing constructor gives a variable, no `Any`.
            Expr::Call(call) => matches!(&*call.func, Expr::Name(name)
            if matches!(name.id.as_str(), "TypeVar" | "NewType" | "ParamSpec" | "TypeVarTuple")
                && source.imports.get(name.id.as_str()).is_some_and(|(target, symbol)| {
                    matches!(*target, "typing" | "typing_extensions")
                        && *symbol == Some(name.id.as_str())
                })),
            other => self.expr(source, other, hops),
        }
    }

    /// An attribute chain `m.Name`, `pkg.sub.Name` or `Class.Name`: its base is a name that one
    /// import binds, or a `ParamSpec` of this module (`P.args`).
    fn attribute(
        &self,
        source: &Source<'_>,
        node: &ruff_python_ast::ExprAttribute,
        hops: usize,
    ) -> bool {
        let attr = node.attr.as_str();
        if hops > 32 || attr.contains("__") || attr == "Any" {
            return false;
        }
        let mut base = &*node.value;
        let mut path = Vec::new();
        while let Expr::Attribute(inner) = base {
            path.push(inner.attr.as_str());
            base = &inner.value;
        }
        let Expr::Name(root) = base else {
            return false;
        };
        let root = root.id.as_str();
        if path
            .iter()
            .any(|part| part.contains("__") || *part == "Any")
            || Binders::count(source.binders, root) != Some(1)
        {
            return false;
        }
        if path.is_empty() && matches!(attr, "args" | "kwargs") {
            if let Some(value) = source
                .assigns
                .get(root)
                .filter(|value| is_param_spec(value))
            {
                return self.alias(source, value, hops + 1);
            }
        }
        let Some(&(target, symbol)) = source.imports.get(root) else {
            return false;
        };
        // The module that the base names: the import itself, or its symbol when that is a module.
        let module = match symbol {
            None => target.to_owned(),
            Some(symbol) => format!("{target}.{symbol}"),
        };
        if self.sources.contains_key(module.as_str()) && path.is_empty() {
            return self.name(&self.sources[module.as_str()], attr, hops + 1);
        }
        if self.sources.contains_key(target) {
            // A name of a scanned module, or a class of it: not followed.
            return false;
        }
        !ClassWrites::shadows(self.writes, target.split('.').next().unwrap_or(target))
    }

    /// The symbol that a name or attribute imports from a module outside the scan, with the module.
    fn outside_symbol<'e>(
        &self,
        source: &'e Source<'_>,
        expr: &'e Expr,
    ) -> Option<(&'e str, &'e str)> {
        match expr {
            Expr::Name(name) => match source.imports.get(name.id.as_str())? {
                (target, Some(symbol)) if !self.sources.contains_key(target) => {
                    Some((target, symbol))
                }
                _ => None,
            },
            Expr::Attribute(node) => match &*node.value {
                Expr::Name(base) => match source.imports.get(base.id.as_str())? {
                    (target, None) if !self.sources.contains_key(target) => {
                        Some((target, node.attr.as_str()))
                    }
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        }
    }

    /// A subscript of this value gives a generic alias, never `Any`: a builtin generic or a name of a
    /// standard module. A class of the scan or a package could define `__class_getitem__`.
    fn subscriptable(&self, source: &Source<'_>, value: &Expr) -> bool {
        if let Expr::Name(name) = value {
            let id = name.id.as_str();
            if BUILTIN_GENERICS.contains(&id) && Binders::builtin_visible(source.binders, id) {
                return true;
            }
        }
        self.outside_symbol(source, value)
            .is_some_and(|(module, symbol)| self.stdlib(module) && symbol != "Any")
    }

    fn typing_form(&self, source: &Source<'_>, value: &Expr, word: &str) -> bool {
        self.outside_symbol(source, value)
            .is_some_and(|(module, symbol)| {
                matches!(module, "typing" | "typing_extensions") && symbol == word
            })
    }

    /// The annotation `expr` is proven to be no `typing.Any`.
    fn expr(&self, source: &Source<'_>, expr: &Expr, hops: usize) -> bool {
        if hops > 32 {
            return false;
        }
        match expr {
            Expr::Name(node) => self.name(source, node.id.as_str(), hops),
            Expr::Attribute(node) => self.attribute(source, node, hops),
            Expr::NoneLiteral(_) | Expr::EllipsisLiteral(_) => true,
            Expr::StringLiteral(text) => crate::parse::expression(text.value.to_str())
                .is_ok_and(|parsed| self.expr(source, &parsed, hops + 1)),
            Expr::Tuple(node) => node
                .elts
                .iter()
                .all(|item| self.expr(source, item, hops + 1)),
            Expr::List(node) => node
                .elts
                .iter()
                .all(|item| self.expr(source, item, hops + 1)),
            Expr::BinOp(node) if node.op == Operator::BitOr => {
                self.expr(source, &node.left, hops + 1) && self.expr(source, &node.right, hops + 1)
            }
            Expr::Subscript(node) => self.subscript(source, node, hops),
            _ => false,
        }
    }

    fn subscript(
        &self,
        source: &Source<'_>,
        node: &ruff_python_ast::ExprSubscript,
        hops: usize,
    ) -> bool {
        if !self.subscriptable(source, &node.value) {
            return false;
        }
        // The arguments of `Literal` are values, and `Annotated` carries metadata after its type.
        if self.typing_form(source, &node.value, "Literal") {
            return true;
        }
        let first = match (
            &*node.slice,
            self.typing_form(source, &node.value, "Annotated"),
        ) {
            (Expr::Tuple(items), true) => items.elts.first(),
            (slice, _) => Some(slice),
        };
        first.is_none_or(|slice| self.expr(source, slice, hops + 1))
    }
}

/// `ParamSpec("P")`: the attributes `args` and `kwargs` of its name are annotations.
fn is_param_spec(value: &Expr) -> bool {
    matches!(value, Expr::Call(call)
        if matches!(&*call.func, Expr::Name(name) if name.id.as_str() == "ParamSpec"))
}

struct Walk<'a> {
    proof: &'a Proof<'a>,
    source: &'a Source<'a>,
    complete: bool,
}

impl<'a> Visitor<'a> for Walk<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        self.complete &= match stmt {
            Stmt::TypeAlias(_) => false,
            Stmt::FunctionDef(node) => node.type_params.is_none(),
            Stmt::ClassDef(node) => node.type_params.is_none(),
            _ => true,
        };
        if self.complete {
            visitor::walk_stmt(self, stmt);
        }
    }

    fn visit_annotation(&mut self, expr: &'a Expr) {
        self.complete &= self.proof.expr(self.source, expr, 0);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        self.complete &= !matches!(expr, Expr::Name(name) if name.id.as_str() == "Any")
            && !matches!(expr, Expr::Attribute(attr) if attr.attr.as_str() == "Any");
        visitor::walk_expr(self, expr);
    }

    fn visit_alias(&mut self, alias: &'a Alias) {
        // The import of `Any` is no use of it; each use is read as an annotation or a name.
        self.complete &= alias.name.as_str() != "*";
    }
}
