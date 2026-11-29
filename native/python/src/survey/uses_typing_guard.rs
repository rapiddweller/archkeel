// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The statements of the scan that can change what a typing factory makes (AD-568).
//!
//! A typing alias such as `Annotated[X, m]` is a value, not a module, as long as nothing replaces
//! the factory. Python replaces a name of the `typing` module only by one of these statements, and
//! the survey withholds the proof when the scan holds any of them:
//!
//! - a store or a delete of an attribute whose name is a factory name, a name of `STDLIB_VALUES` or
//!   `__getitem__`,
//!   `__class_getitem__`, `__call__`, `__dict__`, `__class__` or `__new__`;
//! - a `__setattr__` or `__delattr__` use, unless it is `object.__setattr__(a, "name", v)` with a
//!   literal name that is none of the names above (`object.__setattr__` works on a module);
//! - a write through `vars(..)` or through the result of a `__dict__` read: a read is only an
//!   unpack `**d`, a comparison, an iteration, a subscript load, `len` or a read method;
//! - a write into `sys.modules`, unless the key is a literal other than `typing`,
//!   `typing_extensions` and the modules of `STDLIB_VALUES`.
//!
//! A `setattr` or `delattr` call is a flag of the bound module table (`Bound::attribute_write`).

use std::collections::HashSet;

use crate::module::builtin_roles::{self, Role};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprContext, Stmt};

use crate::module::Module;

/// The standard library names whose call gives a value, never a module (Python 3.12: a path, a
/// number, a date, a logger, a container). The proof needs the name to be the one plain import
/// of its module, and a scan without a store to the name.
pub(super) const STDLIB_VALUES: &[(&str, &[&str])] = &[
    (
        "pathlib",
        &["Path", "PurePath", "PurePosixPath", "PureWindowsPath"],
    ),
    ("decimal", &["Decimal"]),
    ("fractions", &["Fraction"]),
    ("uuid", &["UUID"]),
    (
        "datetime",
        &["date", "datetime", "time", "timedelta", "timezone"],
    ),
    ("logging", &["getLogger"]),
    (
        "collections",
        &["OrderedDict", "defaultdict", "Counter", "deque"],
    ),
];

/// Whether `module.symbol` is one of `STDLIB_VALUES`.
pub(super) fn stdlib_value(module: &str, symbol: &str) -> bool {
    STDLIB_VALUES
        .iter()
        .any(|(name, symbols)| *name == module && symbols.contains(&symbol))
}

/// The generic aliases whose subscript gives an alias object (#2240): `Callable[[Path], str]` is a
/// value when nothing replaces the name. `Annotated`, `Optional`, `Union` and `Literal` keep their own
/// proof (AD-568).
const FACTORIES: &[(&str, &[&str])] = &[
    (
        "typing",
        &[
            "Callable",
            "Dict",
            "FrozenSet",
            "Iterable",
            "Iterator",
            "List",
            "Mapping",
            "MutableMapping",
            "MutableSequence",
            "Sequence",
            "Set",
            "Tuple",
            "Type",
            "Awaitable",
            "Coroutine",
            "Collection",
            "Generator",
            "AsyncIterator",
            "AsyncIterable",
            "Final",
            "ClassVar",
        ],
    ),
    ("typing_extensions", &["Callable", "Final"]),
    (
        "collections.abc",
        &[
            "Callable",
            "Iterable",
            "Iterator",
            "Mapping",
            "MutableMapping",
            "MutableSequence",
            "MutableSet",
            "Sequence",
            "Set",
            "Awaitable",
            "Coroutine",
            "Collection",
            "Generator",
            "AsyncIterator",
            "AsyncIterable",
        ],
    ),
];

/// Whether `symbol` is a generic alias that `FACTORIES` names for any of its modules.
pub(super) fn generic_alias(symbol: &str) -> bool {
    FACTORIES
        .iter()
        .any(|(_, symbols)| symbols.contains(&symbol))
}

/// The typing forms that a store must not name.
const TYPING_FORMS: [&str; 6] = [
    "Annotated",
    "Optional",
    "Union",
    "Literal",
    "TypeVar",
    "NewType",
];

/// The special attributes of an object that a store must not name.
const SPECIAL: [&str; 6] = [
    "__getitem__",
    "__class_getitem__",
    "__call__",
    "__dict__",
    "__class__",
    "__new__",
];

/// The methods of a mapping that change nothing.
const READS: [&str; 5] = ["keys", "items", "values", "get", "copy"];

/// True when a statement of one of the modules can change what a typing factory makes.
pub(super) fn withheld(modules: &[Module]) -> bool {
    let mut guard = Guard::default();
    for module in modules {
        guard.sys = SysNames::of(&module.tree.body);
        guard.visit_body(&module.tree.body);
    }
    guard.hit
}

/// The names that a module binds to the `sys` module and to its `modules` table.
#[derive(Default)]
struct SysNames {
    /// `import sys`, `import sys as s`.
    module: HashSet<String>,
    /// `from sys import modules`, `from sys import modules as m`.
    table: HashSet<String>,
}

impl SysNames {
    fn of(body: &[Stmt]) -> Self {
        let mut found = Self::default();
        let mut walk = ImportWalk(&mut found);
        walk.visit_body(body);
        found
    }
}

struct ImportWalk<'a>(&'a mut SysNames);

impl<'a> Visitor<'a> for ImportWalk<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::Import(node) => node
                .names
                .iter()
                .filter(|alias| alias.name.as_str() == "sys")
                .for_each(|alias| self.0.bind_module(alias)),
            Stmt::ImportFrom(node) => {
                // `from os import sys as there` binds the module `sys` under another name.
                node.names
                    .iter()
                    .filter(|alias| alias.name.as_str() == "sys")
                    .for_each(|alias| self.0.bind_module(alias));
                let from_sys = node.module.as_deref() == Some("sys") && node.level == 0;
                // `from sys import *` binds `modules` too.
                node.names
                    .iter()
                    .filter(|alias| from_sys && matches!(alias.name.as_str(), "modules" | "*"))
                    .for_each(|alias| self.0.bind_table(alias));
            }
            _ => {}
        }
        visitor::walk_stmt(self, stmt);
    }
}

impl SysNames {
    fn bind_module(&mut self, alias: &ruff_python_ast::Alias) {
        let bound = alias.asname.as_ref().map_or("sys", |name| name.as_str());
        self.module.insert(bound.to_owned());
    }

    fn bind_table(&mut self, alias: &ruff_python_ast::Alias) {
        let bound = alias
            .asname
            .as_ref()
            .map_or("modules", |name| name.as_str());
        self.table.insert(bound.to_owned());
    }
}

#[derive(Default)]
struct Guard {
    hit: bool,
    sys: SysNames,
}

fn named(name: &str) -> bool {
    generic_alias(name)
        || TYPING_FORMS.contains(&name)
        || SPECIAL.contains(&name)
        || STDLIB_VALUES
            .iter()
            .any(|(_, values)| values.contains(&name))
}

fn mapping_of(expr: &Expr) -> bool {
    match expr {
        Expr::Attribute(node) => node.attr.as_str() == "__dict__",
        Expr::Call(call) => matches!(&*call.func, Expr::Name(name) if name.id.as_str() == "vars"),
        _ => false,
    }
}

fn literal_other_than_typing(expr: &Expr) -> bool {
    matches!(expr, Expr::StringLiteral(text)
        if !matches!(text.value.to_str(), "typing" | "typing_extensions")
            && STDLIB_VALUES.iter().all(|(module, _)| *module != text.value.to_str()))
}

impl Guard {
    /// True when `expr` is the import table: `.modules` of any receiver (the receiver can be `sys`
    /// under another name, `importlib.import_module("sys")` or `sys.modules["sys"]`), or a name
    /// from `from sys import modules` or `from sys import *`. A local dict that is named
    /// `modules` is none of these (#2240).
    fn modules_table(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Attribute(node) => node.attr.as_str() == "modules",
            Expr::Name(name) => self.sys.table.contains(name.id.as_str()),
            _ => false,
        }
    }

    /// True when `expr` is the namespace of any receiver (`x.__dict__`, `vars(x)`): the receiver can
    /// be `sys` under a name that this survey does not track, and `modules` is a key of it (#2240).
    fn sys_namespace(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Attribute(node) => node.attr.as_str() == "__dict__",
            Expr::Call(call) => {
                matches!(&*call.func, Expr::Name(name) if name.id.as_str() == "vars")
                    && !call.arguments.args.is_empty()
            }
            _ => false,
        }
    }

    /// True when a read of the table out of a mapping can give `modules`: a key that is no literal,
    /// or the literal `modules`.
    fn names_table_key(key: Option<&Expr>) -> bool {
        match key {
            Some(Expr::StringLiteral(text)) => text.value.to_str() == "modules",
            _ => true,
        }
    }

    /// True when a call returns `sys` (`import_module("sys")`) or reads the table out of the
    /// namespace of `sys` (`sys.__dict__.get("modules")`, `.items()`, `.values()`, `.copy()`).
    fn sys_call(&self, call: &ruff_python_ast::ExprCall) -> bool {
        let first = call.arguments.args.first();
        let loader = match &*call.func {
            Expr::Name(name) => name.id.as_str(),
            Expr::Attribute(node) => node.attr.as_str(),
            _ => "",
        };
        let literal_sys =
            matches!(first, Some(Expr::StringLiteral(text)) if text.value.to_str() == "sys");
        if matches!(loader, "import_module" | "__import__") && literal_sys {
            return true;
        }
        // Any call that is given the literal "modules" can read the table out of any receiver:
        // `getattr(x, "modules")`, `x.__getattribute__("modules")`, `attrgetter("modules")(x)`.
        let names_table = call.arguments.args.iter().any(
            |arg| matches!(arg, Expr::StringLiteral(text) if text.value.to_str() == "modules"),
        );
        if names_table {
            return true;
        }
        let Expr::Attribute(node) = &*call.func else {
            return false;
        };
        // `sys.modules.get("sys")`, `.pop("sys")`: the table gives `sys` itself.
        if self.modules_table(&node.value)
            && matches!(node.attr.as_str(), "get" | "pop" | "setdefault")
            && literal_sys
        {
            return true;
        }
        self.sys_namespace(&node.value)
            && match node.attr.as_str() {
                "items" | "values" | "copy" => true,
                "get" => Self::names_table_key(first),
                _ => false,
            }
    }

    /// True when a subscript load gives the table or `sys`: `sys.__dict__["modules"]`,
    /// `vars(sys)[key]`, `sys.modules["sys"]`.
    fn sys_subscript(&self, node: &ruff_python_ast::ExprSubscript) -> bool {
        let literal_sys =
            matches!(&*node.slice, Expr::StringLiteral(text) if text.value.to_str() == "sys");
        (self.sys_namespace(&node.value) && Self::names_table_key(Some(&node.slice)))
            || (self.modules_table(&node.value) && literal_sys)
    }

    /// Visit the receiver of `sys.modules`; the plain name `sys` itself is no bare use of the module.
    fn sys_base(&mut self, value: &Expr) {
        let plain = matches!(value, Expr::Name(name) if self.sys.module.contains(name.id.as_str()));
        if !plain {
            self.visit_expr(value);
        }
    }

    /// A read form of the table or of a mapping reads it and keeps it where it is.
    fn reads(&self, expr: &Expr) -> bool {
        mapping_of(expr) || self.modules_table(expr)
    }

    /// Visit an expression that may be a mapping read; a read keeps the guard quiet.
    fn read(&mut self, expr: &Expr) {
        if self.reads(expr) {
            match expr {
                Expr::Call(call) => self.visit_arguments(&call.arguments),
                Expr::Attribute(node) => self.sys_base(&node.value),
                _ => {}
            }
        } else {
            self.visit_expr(expr);
        }
    }

    fn object_setattr(
        &mut self,
        call: &ruff_python_ast::ExprCall,
        node: &ruff_python_ast::ExprAttribute,
    ) -> bool {
        let on_object = matches!(&*node.value, Expr::Name(name) if name.id.as_str() == "object");
        let literal = call.arguments.args.get(1).and_then(|name| match name {
            Expr::StringLiteral(text) => Some(text.value.to_str()),
            _ => None,
        });
        if !(on_object && literal.is_some_and(|name| !named(name))) {
            self.hit = true;
        }
        for arg in call.arguments.args.iter() {
            self.visit_expr(arg);
        }
        true
    }

    /// A call: the write methods of `sys.modules`, `__setattr__` forms, readers of a mapping.
    fn call<'a>(&mut self, expr: &'a Expr, call: &'a ruff_python_ast::ExprCall) {
        self.hit |= mapping_of(expr);
        self.hit |= self.sys_call(call);
        if let Expr::Attribute(node) = &*call.func {
            let method = node.attr.as_str();
            if matches!(method, "__setattr__" | "__delattr__") && self.object_setattr(call, node) {
                return;
            }
            if self.modules_table(&node.value)
                && matches!(
                    method,
                    "update" | "setdefault" | "pop" | "popitem" | "clear"
                )
            {
                self.hit = true;
            }
            if READS.contains(&method) && self.reads(&node.value) {
                self.read(&node.value);
                self.visit_arguments(&call.arguments);
                return;
            }
        }
        if matches!(&*call.func, Expr::Name(name) if builtin_roles::has(name.id.as_str(), Role::MAPPING_READER))
        {
            call.arguments.args.iter().for_each(|arg| self.read(arg));
            call.arguments
                .keywords
                .iter()
                .for_each(|key| self.visit_expr(&key.value));
            return;
        }
        call.arguments.keywords.iter().for_each(|key| {
            if key.arg.is_none() {
                self.read(&key.value);
            } else {
                self.visit_expr(&key.value);
            }
        });
        self.visit_expr(&call.func);
        call.arguments
            .args
            .iter()
            .for_each(|arg| self.visit_expr(arg));
    }
}

impl<'a> Visitor<'a> for Guard {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if let Stmt::For(node) = stmt {
            self.read(&node.iter);
            self.visit_expr(&node.target);
            self.visit_body(&node.body);
            self.visit_body(&node.orelse);
            return;
        }
        visitor::walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Attribute(node) => {
                let attr = node.attr.as_str();
                if node.ctx != ExprContext::Load && named(attr) {
                    self.hit = true;
                }
                if matches!(attr, "__setattr__" | "__delattr__") {
                    // A call with a name argument is judged in `Expr::Call`; any other use is a write.
                    self.hit = true;
                }
                // An attribute named `sys` (`os.sys`) is the module `sys` held by another module.
                if attr == "sys" && node.ctx == ExprContext::Load {
                    self.hit = true;
                }
                // A read form of the table never reaches here, so this use hands the table on or
                // replaces it: `m = sys.modules`, `f(sys.modules)`, `sys.modules = d`.
                if self.modules_table(expr) {
                    self.hit = true;
                }
                if mapping_of(expr) {
                    // `sys.__dict__` handed on is the namespace of `sys`, and `modules` is a key.
                    self.hit = true;
                }
                if matches!(&*node.value, Expr::Name(name) if self.sys.module.contains(name.id.as_str()))
                {
                    return;
                }
            }
            // The module `sys` or its table as a bare value can be handed to code that writes it.
            Expr::Name(name)
                if name.ctx == ExprContext::Load
                    && (self.sys.module.contains(name.id.as_str())
                        || self.sys.table.contains(name.id.as_str())) =>
            {
                self.hit = true;
            }
            Expr::Subscript(node) => {
                self.hit |= node.ctx == ExprContext::Load && self.sys_subscript(node);
                if node.ctx != ExprContext::Load && self.modules_table(&node.value) {
                    self.hit |= !literal_other_than_typing(&node.slice);
                }
                if node.ctx != ExprContext::Load && mapping_of(&node.value) {
                    self.hit = true;
                }
                if node.ctx == ExprContext::Load || self.modules_table(&node.value) {
                    self.read(&node.value);
                } else {
                    self.visit_expr(&node.value);
                }
                self.visit_expr(&node.slice);
                return;
            }
            Expr::Call(call) => {
                self.call(expr, call);
                return;
            }
            Expr::Compare(node) => {
                node.operands.iter().for_each(|item| self.read(item));
                return;
            }
            _ => {}
        }
        if mapping_of(expr) {
            // A mapping read that is no read form: its result may be written.
            self.hit = true;
        }
        visitor::walk_expr(self, expr);
    }
}
