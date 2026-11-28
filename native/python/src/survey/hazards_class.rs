// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The classes of the scan whose instances cannot be a module object (AD-1540, #2142).
//!
//! A read of a re-exported module name (`x.cp`) is a site when `x` can be the project module that
//! holds the loader (AD-1152). `self` of a method is not that module when its class is proven
//! here: a module-level class, bound once, whose bases are proven classes of the scan or known
//! plain bases, with no metaclass and no `__new__`. A class that has no such proof, and each
//! class that a class without a proof extends, stays unproven: `ModuleType` is the one base that
//! can give an instance that is a module (`sys.modules[name].__class__ = K`).

use std::collections::{HashMap, HashSet};

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ModModule, Stmt, StmtClassDef};

use crate::module::Module;
use crate::survey::binders::Binders;

/// The qualified names (`app.models.Foo`) of the proven classes.
pub(in crate::survey) type Classes = HashSet<String>;

/// The builtin bases that give an instance no module. A name that is not imported and not a class of
/// the module is read as the builtin.
const BUILTIN_BASES: [&str; 12] = [
    "object",
    "Exception",
    "BaseException",
    "ValueError",
    "RuntimeError",
    "TypeError",
    "KeyError",
    "OSError",
    "dict",
    "list",
    "set",
    "tuple",
];

/// The library bases that give an instance no module, by their qualified name. The final name alone
/// is no identity: a project class can be named `ABC`.
const PLAIN_QUALIFIED: [&str; 10] = [
    "abc.ABC",
    "enum.Enum",
    "enum.IntEnum",
    "enum.StrEnum",
    "enum.Flag",
    "enum.IntFlag",
    "typing.Generic",
    "typing.Protocol",
    "typing.NamedTuple",
    "typing.TypedDict",
];

/// The decorators that return their class, by their qualified name.
const CLASS_DECORATORS: [&str; 5] = [
    "dataclasses.dataclass",
    "typing.final",
    "typing_extensions.final",
    "functools.total_ordering",
    "enum.unique",
];

/// The import bindings, the binders and the names that the scan writes through an attribute or a string.
type Ctx<'a> = (
    &'a HashMap<String, Vec<String>>,
    &'a Binders,
    &'a HashSet<String>,
);

/// What one class names as its bases.
enum Base {
    Plain,
    Class(String),
    Unknown,
}

struct Def {
    bases: Vec<Base>,
    plain: bool,
}

/// The proven classes of all modules; `imports` holds the import bindings of each module.
pub(in crate::survey) fn instances(
    modules: &[Module],
    imports: &[&HashMap<String, Vec<String>>],
    binders: &[Binders],
) -> Classes {
    let mut replaced = HashSet::new();
    for module in modules {
        written(&module.tree, &mut replaced);
        // A source root that holds `dataclasses.py` shadows the library: its names are not trusted.
        let root = module.name.split('.').next().unwrap_or(&module.name);
        replaced.insert(format!("module:{root}"));
    }
    // A write of `__new__` outside a class body, or the text `__new__` as a string, gives no proof.
    if replaced.contains("__new__") {
        return Classes::new();
    }
    let replaced = &replaced;
    let mut defs: HashMap<String, Def> = HashMap::new();
    let mut taken: HashSet<String> = HashSet::new();
    for ((module, imports), binders) in modules.iter().zip(imports).zip(binders) {
        let local: HashSet<&str> = top_level(&module.tree)
            .map(|def| def.name.as_str())
            .collect();
        for def in top_level(&module.tree) {
            let qualified = format!("{}.{}", module.name, def.name.as_str());
            let mut facts = facts(def, &module.name, &local, (imports, binders, replaced));
            // Another binder of the name (`K = factory`, a star import) replaces the class.
            let once = binders.count_beside_stars(def.name.as_str()) == Some(1);
            facts.plain &= once && binders.stars.is_empty();
            if defs.insert(qualified.clone(), facts).is_some() {
                // The name is bound twice in the module: neither binding is proven.
                taken.insert(qualified);
            }
        }
        // A class that is no statement of the module body: it and its bases get no proof.
        for def in nested(&module.tree) {
            taken.insert(format!("{}.{}", module.name, def.name.as_str()));
            let bases = facts(def, &module.name, &local, (imports, binders, replaced)).bases;
            taken.extend(bases.into_iter().filter_map(Base::class));
        }
    }
    let mut proven: Classes = defs
        .iter()
        .filter(|(name, def)| {
            let last = name.rsplit('.').next().unwrap_or(name);
            def.plain && !taken.contains(*name) && !replaced.contains(last)
        })
        .map(|(name, _)| name.clone())
        .collect();
    // The greatest fixpoint: a class is proven while its bases are, and its subclasses are.
    loop {
        let before = proven.len();
        let broken: Vec<String> = proven
            .iter()
            .filter(|name| {
                !defs[*name].bases.iter().all(|base| match base {
                    Base::Plain => true,
                    Base::Class(other) => {
                        proven.contains(other) || plain_import(other, &defs, replaced)
                    }
                    Base::Unknown => false,
                })
            })
            .cloned()
            .collect();
        proven.retain(|name| !broken.contains(name));
        let loose: Vec<String> = defs
            .iter()
            .filter(|(name, _)| !proven.contains(*name))
            .flat_map(|(_, def)| &def.bases)
            .filter_map(|base| match base {
                Base::Class(other) if defs.contains_key(other) => Some(other.clone()),
                _ => None,
            })
            .collect();
        proven.retain(|name| !loose.contains(name));
        if proven.len() == before {
            return proven;
        }
    }
}

/// An imported base that no module of the scan defines and that is a plain library class.
/// True when a qualified library name is no name that the scan writes (`dc.dataclass = wrap`) and
/// its top module is no source root of the scan (a project `dataclasses.py`).
fn library(name: &str, replaced: &HashSet<String>) -> bool {
    let last = name.rsplit('.').next().unwrap_or(name);
    let root = name.split('.').next().unwrap_or(name);
    !replaced.contains(last) && !replaced.contains(&format!("module:{root}"))
}

fn plain_import(origin: &str, defs: &HashMap<String, Def>, replaced: &HashSet<String>) -> bool {
    !defs.contains_key(origin) && PLAIN_QUALIFIED.contains(&origin) && library(origin, replaced)
}

/// The names that a module writes through an attribute (`mid.K = v`, `del mid.K`) and every string
/// that it holds (`setattr(mid, 'K', v)`, `vars(mid)['K'] = v`, `globals()['K']`): a class of that
/// name can be replaced without a second binder in its module.
fn written(tree: &ModModule, names: &mut HashSet<String>) {
    struct Find<'n>(&'n mut HashSet<String>);
    impl<'a> Visitor<'a> for Find<'_> {
        fn visit_expr(&mut self, expr: &'a Expr) {
            match expr {
                Expr::StringLiteral(text) => {
                    self.0.insert(text.value.to_str().to_owned());
                }
                Expr::Attribute(node) if node.ctx != ruff_python_ast::ExprContext::Load => {
                    self.0.insert(node.attr.as_str().to_owned());
                }
                _ => {}
            }
            visitor::walk_expr(self, expr);
        }
    }
    Find(names).visit_body(&tree.body);
}

fn top_level(tree: &ModModule) -> impl Iterator<Item = &StmtClassDef> {
    tree.body.iter().filter_map(|stmt| match stmt {
        Stmt::ClassDef(def) => Some(def),
        _ => None,
    })
}

impl Base {
    fn class(self) -> Option<String> {
        match self {
            Base::Class(name) => Some(name),
            _ => None,
        }
    }
}

/// The classes that are no statement of the module body.
fn nested(tree: &ModModule) -> Vec<&StmtClassDef> {
    let mut found = Nested(Vec::new());
    for stmt in &tree.body {
        match stmt {
            Stmt::ClassDef(def) => found.visit_body(&def.body),
            _ => found.visit_stmt(stmt),
        }
    }
    found.0
}

/// The classes below a statement.
struct Nested<'a>(Vec<&'a StmtClassDef>);

impl<'a> Visitor<'a> for Nested<'a> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if let Stmt::ClassDef(def) = stmt {
            self.0.push(def);
        }
        visitor::walk_stmt(self, stmt);
    }
}

fn facts(
    def: &StmtClassDef,
    module: &str,
    local: &HashSet<&str>,
    (imports, binders, replaced): Ctx,
) -> Def {
    let bases: Vec<&Expr> = def
        .arguments
        .iter()
        .flat_map(|arguments| arguments.args.iter())
        .collect();
    // A keyword is a metaclass or another class argument: no proof.
    let keyword = def
        .arguments
        .iter()
        .any(|arguments| !arguments.keywords.is_empty());
    Def {
        bases: bases
            .into_iter()
            .map(|base| resolve(base, module, local, (imports, binders, replaced)))
            .collect(),
        plain: !keyword
            && plain_body(&def.body)
            && def.type_params.is_none()
            && decorated(def, (imports, binders, replaced)),
    }
}

/// A class decorator can return any value; these are the ones that return the class. The name must
/// resolve through the imports, and its root name must have no other binder: a project function can
/// be named `dataclass`, and `dataclass = wrap` replaces the import. A call (`final(wrap)`) is no form.
fn decorated(def: &StmtClassDef, (imports, binders, replaced): Ctx) -> bool {
    def.decorator_list.iter().all(|decorator| {
        let name = &decorator.expression;
        let root = root_name(name).is_some_and(|id| {
            binders.count_beside_stars(id) == Some(1) && binders.stars.is_empty()
        });
        // `dc.dataclass = wrap` replaces the function in the module that the import names.
        root && qualified(name, imports).is_some_and(|found| {
            CLASS_DECORATORS.contains(&found.as_str()) && library(&found, replaced)
        })
    })
}

/// True when the root name of a name or a chain is not a builtin or local that others bind.
fn unique_root(expr: &Expr, binders: &Binders) -> bool {
    let Some(id) = root_name(expr) else {
        return false;
    };
    // A builtin has no binder; a class or an import has exactly one; a star import hides binders.
    binders.stars.is_empty()
        && binders
            .count_beside_stars(id)
            .is_some_and(|count| count <= 1)
}

fn root_name(expr: &Expr) -> Option<&str> {
    match expr {
        Expr::Name(node) => Some(node.id.as_str()),
        Expr::Attribute(node) => root_name(&node.value),
        _ => None,
    }
}

/// The qualified name of a name or an attribute chain whose root name has one import origin.
fn qualified(expr: &Expr, imports: &HashMap<String, Vec<String>>) -> Option<String> {
    match expr {
        Expr::Name(node) => match imports.get(node.id.as_str()).map(Vec::as_slice) {
            Some([origin]) => Some(origin.clone()),
            _ => None,
        },
        Expr::Attribute(node) => Some(format!(
            "{}.{}",
            qualified(&node.value, imports)?,
            node.attr.as_str()
        )),
        _ => None,
    }
}

/// True when the body holds only forms that cannot bind `__new__`: a string or `...`, `pass`, a
/// method that is not `__new__`, a nested class, an assignment to names other than `__new__`. An
/// import, a `match`, a loop, an `if`, a `with` or a `try` in a class body gives no proof.
/// True when an expression binds a name with `:=`: `x = (__new__ := alloc)` binds the hook.
fn walrus(expr: &Expr) -> bool {
    struct Find(bool);
    impl<'a> Visitor<'a> for Find {
        fn visit_expr(&mut self, expr: &'a Expr) {
            self.0 |= matches!(expr, Expr::Named(_));
            visitor::walk_expr(self, expr);
        }
    }
    let mut find = Find(false);
    find.visit_expr(expr);
    find.0
}

/// True when the defaults or the annotations of a method bind a name with `:=`.
fn header_walrus(def: &ruff_python_ast::StmtFunctionDef) -> bool {
    struct Find(bool);
    impl<'a> Visitor<'a> for Find {
        fn visit_expr(&mut self, expr: &'a Expr) {
            self.0 |= matches!(expr, Expr::Named(_));
            visitor::walk_expr(self, expr);
        }
    }
    let mut find = Find(false);
    find.visit_parameters(&def.parameters);
    if let Some(returns) = &def.returns {
        find.visit_expr(returns);
    }
    find.0
}

fn plain_body(body: &[Stmt]) -> bool {
    let named = |expr: &Expr| matches!(expr, Expr::Name(n) if n.id.as_str() != "__new__");
    body.iter().all(|stmt| match stmt {
        Stmt::Pass(_) => true,
        Stmt::Expr(node) => matches!(
            &*node.value,
            Expr::StringLiteral(_) | Expr::EllipsisLiteral(_)
        ),
        // A decorator, a default or an annotation is evaluated in the class scope: no `:=` there.
        Stmt::FunctionDef(node) => {
            node.name.as_str() != "__new__"
                && node.decorator_list.is_empty()
                && !header_walrus(node)
        }
        Stmt::ClassDef(node) => {
            node.name.as_str() != "__new__"
                && node.decorator_list.is_empty()
                && node.arguments.is_none()
        }
        Stmt::Assign(node) => node.targets.iter().all(named) && !walrus(&node.value),
        Stmt::AnnAssign(node) => {
            named(&node.target)
                && !walrus(&node.annotation)
                && node.value.as_deref().is_none_or(|value| !walrus(value))
        }
        _ => false,
    })
}

fn resolve(
    base: &Expr,
    module: &str,
    local: &HashSet<&str>,
    (imports, binders, replaced): Ctx,
) -> Base {
    match base {
        // `B[int]` calls `B.__class_getitem__`, which can return any class: only a library base,
        // whose subscription returns the class, keeps its proof.
        Expr::Subscript(node) => {
            match resolve(&node.value, module, local, (imports, binders, replaced)) {
                Base::Class(name) if PLAIN_QUALIFIED.contains(&name.as_str()) => Base::Class(name),
                _ => Base::Unknown,
            }
        }
        // The root name of an import must have no other binder: `ABC = Alloc` replaces the base.
        Expr::Attribute(_) | Expr::Name(_) if !unique_root(base, binders) => Base::Unknown,
        Expr::Attribute(_) => qualified(base, imports).map_or(Base::Unknown, Base::Class),
        Expr::Name(node) => {
            let id = node.id.as_str();
            match imports.get(id).map(Vec::as_slice) {
                Some([origin]) => Base::Class(origin.clone()),
                Some(_) => Base::Unknown,
                None if local.contains(id) => Base::Class(format!("{module}.{id}")),
                None if BUILTIN_BASES.contains(&id) && binders.builtin_visible(id) => Base::Plain,
                None => Base::Unknown,
            }
        }
        _ => Base::Unknown,
    }
}
