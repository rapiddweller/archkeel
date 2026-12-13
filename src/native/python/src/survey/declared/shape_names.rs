// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The binding of a name in a written type (AD-550): what the module binds it to, by the binder
//! rules of AD-504 and AD-518, never by its spelling.
//!
//! A name is proven when it is a builtin that no statement of the module hides, or when exactly one
//! plain statement of the module body binds it: a `def`, a `class`, a value, or one plain import.
//! Any other name carries the cause that stopped the proof, and the model reads it as a named gap.

use crate::module::builtin_roles::{self, Role};
use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::Target;
use archkeel_facts::pyminor::PyMinor;
use archkeel_facts::type_shape::{Binding, Unproven};
use archkeel_facts::{ImportFact, Record};
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Decorator, Expr, Stmt, StmtClassDef};
use ruff_text_size::Ranged;

use crate::module::{first_part, Module};
use crate::survey::annotation_forms::inert_annotation;
use crate::survey::binders::Binders;
use crate::survey::bound::Bound;
use crate::survey::bound_kind::Kind;
use crate::survey::class_writes::{future_annotations, ClassWrites};
use crate::survey::hazards_split::RootShadows;

/// CPython 3.10–3.13 (AD-3954): both metaclasses inherit type's union slots.
/// Generic returns a typing alias. EnumType instead looks up a member by key.
const PLAIN_BASES: [(&str, &str, &[&str]); 2] = [
    ("abc", "ABC", &["ABCMeta"]),
    (
        "typing",
        "Protocol",
        &[
            "ABCMeta",
            "_ProtocolMeta",
            "Generic",
            "_GenericAlias",
            "_generic_class_getitem",
        ],
    ),
];

pub(in crate::survey) fn plain_annotations(
    minor: PyMinor,
    targets: &[Target],
    (shadows, writes, complete): (&RootShadows, &ClassWrites, bool),
    imports: &[Record<ImportFact>],
    sets: (&HashSet<String>, &HashSet<String>),
    (modules, bounds, written): (&[Module], &[Bound], &HashSet<String>),
) -> HashSet<String> {
    let mut bases = HashSet::new();
    if !complete
        || !(10..=13).contains(&minor.number())
        || shadows.shadows("abc")
        || writes.can_replace_binding("abc")
    {
        return bases;
    }
    for (module, class, dependencies) in PLAIN_BASES {
        if !shadows.shadows(module)
            && !writes.can_write(module)
            && !writes.can_write(class)
            && dependencies.iter().all(|name| !writes.can_write(name))
            && targets
                .iter()
                .any(|target| matches!(target, Target::Builtin { name, .. } if name == module))
        {
            bases.insert(format!("{module}.{class}"));
        }
    }
    // CPython 3.11 Lib/dataclasses.py: without slots, _process_class returns cls.
    if minor.number() != 11
        || shadows.shadows("dataclasses")
        || modules.iter().any(|m| first_part(&m.name) == "dataclasses")
        || ["dataclasses", "dataclass", "_process_class", "__code__"]
            .iter()
            .any(|name| writes.can_replace_binding(name))
    {
        return bases;
    }
    let Some(bindings) = dataclass_bindings(targets, imports, sets) else {
        return bases;
    };
    let mut proven = Vec::new();
    for (module, bound) in modules.iter().zip(bounds) {
        let Some(names) = bindings.get(module.name.as_str()) else {
            continue;
        };
        let mut uses = DataclassUses {
            names,
            exposed: false,
        };
        uses.visit_body(&module.tree.body);
        if uses.exposed {
            return bases;
        }
        if written.contains(&module.name) || names.keys().any(|name| writes.can_write(name)) {
            continue;
        }
        let deferred = future_annotations(&module.tree);
        for stmt in &module.tree.body {
            let Stmt::ClassDef(node) = stmt else { continue };
            if bound.sole(node.name.as_str(), node.start())
                && !writes.can_write(node.name.as_str())
                && dataclass(node, names, deferred)
            {
                proven.push(format!("{}.{}", module.name, node.name));
            }
        }
    }
    bases.extend(proven);
    bases
}

#[derive(PartialEq, Eq)]
enum DataclassBinding {
    Module,
    Factory,
}

type Bindings<'a> = HashMap<&'a str, DataclassBinding>;

fn dataclass_bindings<'a>(
    targets: &[Target],
    imports: &'a [Record<ImportFact>],
    (sole, ambiguous): (&HashSet<String>, &HashSet<String>),
) -> Option<HashMap<&'a str, Bindings<'a>>> {
    let standard: HashSet<_> = targets
        .iter()
        .filter_map(|target| match target {
            Target::Builtin { name, .. } if name == "dataclasses" => Some(target.import_id()),
            _ => None,
        })
        .collect();
    let mut bindings = HashMap::<_, Bindings>::new();
    for record in imports {
        let data = record.payload().data();
        if data.target_module.as_str() != "dataclasses" {
            continue;
        }
        let id = record.fact_id().as_str();
        if !standard.contains(record.fact_id())
            || !data.module_level_import
            || data.under_type_checking
            || data.relative_level != 0
            || !sole.contains(id)
            || ambiguous.contains(id)
        {
            return None;
        }
        let kind = match data.symbol.as_deref() {
            None => DataclassBinding::Module,
            Some("dataclass") => DataclassBinding::Factory,
            Some("KW_ONLY" | "field" | "replace" | "fields" | "asdict" | "is_dataclass") => {
                continue
            }
            _ => return None,
        };
        bindings
            .entry(data.source_module.as_str())
            .or_default()
            .insert(data.binding.as_deref()?, kind);
    }
    Some(bindings)
}

// An escaped module or function exposes the globals that dataclass reads.
struct DataclassUses<'a> {
    names: &'a Bindings<'a>,
    exposed: bool,
}

impl<'a> Visitor<'a> for DataclassUses<'_> {
    fn visit_decorator(&mut self, decorator: &'a Decorator) {
        let factory = match &decorator.expression {
            Expr::Call(call)
                if call.arguments.args.is_empty()
                    && call
                        .arguments
                        .keywords
                        .iter()
                        .all(|kw| matches!(kw.value, Expr::BooleanLiteral(_))) =>
            {
                &*call.func
            }
            expr => expr,
        };
        if !matches!(factory, Expr::Name(name) if self.names.get(name.id.as_str()) == Some(&DataclassBinding::Factory))
        {
            visitor::walk_decorator(self, decorator);
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Call(call) = expr {
            let direct = matches!(&*call.func, Expr::Attribute(attr)
                if matches!(attr.attr.as_str(), "fields" | "replace")
                && matches!(&*attr.value, Expr::Name(name) if self.names.get(name.id.as_str()) == Some(&DataclassBinding::Module)));
            if direct {
                self.visit_arguments(&call.arguments);
                return;
            }
        }
        self.exposed |=
            matches!(expr, Expr::Name(name) if self.names.contains_key(name.id.as_str()));
        visitor::walk_expr(self, expr);
    }
}

fn dataclass(node: &StmtClassDef, names: &Bindings<'_>, deferred: bool) -> bool {
    let [decorator] = node.decorator_list.as_slice() else {
        return false;
    };
    let factory = match &decorator.expression {
        Expr::Call(call) if call.arguments.args.is_empty() => {
            let [option] = call.arguments.keywords.as_ref() else {
                return false;
            };
            if !option
                .arg
                .as_ref()
                .is_some_and(|arg| arg.as_str() == "frozen")
                || !matches!(&option.value, Expr::BooleanLiteral(flag) if flag.value)
            {
                return false;
            }
            &*call.func
        }
        expr => expr,
    };
    let inert = |expr| deferred || inert_annotation(expr);
    let fields = node.body.iter().all(|stmt| match stmt {
        Stmt::Pass(_) => true,
        Stmt::Expr(expr) => matches!(&*expr.value, Expr::StringLiteral(_)),
        Stmt::AnnAssign(field) => {
            matches!(&*field.target, Expr::Name(name) if name.id.starts_with(char::is_alphabetic))
                && inert(Some(&field.annotation))
                && field.value.as_deref().is_none_or(|value| {
                    value.is_literal_expr() || matches!(value, Expr::Tuple(t) if t.elts.is_empty())
                })
        }
        Stmt::FunctionDef(method) => {
            method.decorator_list.is_empty()
                && method.type_params.is_none()
                && inert(method.returns.as_deref())
                && method.parameters.iter().all(|param| {
                    param.default().is_none_or(Expr::is_literal_expr) && inert(param.annotation())
                })
        }
        _ => false,
    });
    fields
        && node.arguments.is_none()
        && node.type_params.is_none()
        && matches!(factory, Expr::Name(name) if names.get(name.id.as_str()) == Some(&DataclassBinding::Factory))
        && super::kind::no_annotation_hooks(node)
}

/// The names that a written type of a function cannot read from the module.
#[derive(Default)]
pub(in crate::survey) struct Hidden<'w> {
    /// The names that the enclosing class body and the type parameters bind.
    pub(super) names: HashSet<String>,
    /// For a method on Python 3.14 (#1523): the class namespace when the annotation is evaluated.
    pub(super) lazy: Option<Lazy<'w>>,
}

/// The names that the namespace of a class can hold after its statement (#1523).
pub(super) struct Lazy<'w> {
    /// The `__slots__` entries of the class; `None` when the body computes them.
    pub(super) slots: Option<&'w HashSet<String>>,
    /// The attribute names that the files store.
    pub(super) writes: &'w ClassWrites,
}

impl Hidden<'_> {
    /// Why the type cannot read `name` from the module, if it cannot.
    pub(super) fn cause(&self, name: &str) -> Option<Unproven> {
        if self.names.contains(name) {
            return Some(Unproven::Hidden);
        }
        let lazy = self.lazy.as_ref()?;
        let held =
            lazy.slots.is_none_or(|slots| slots.contains(name)) || lazy.writes.can_write(name);
        held.then_some(Unproven::LazyClassNamespace)
    }
}

/// What a plain import of the module brings.
enum Import {
    /// `from m import n`: the qualified name `m.n`.
    Name(String),
    /// `import m` or `import m.n as k`: the module object.
    Module(String),
}

/// The bindings of one module body.
pub(in crate::survey) struct Names<'a> {
    module: &'a str,
    bound: &'a Bound,
    names: HashSet<String>,
    binders: &'a Binders,
    imports: HashMap<String, Import>,
}

impl<'a> Names<'a> {
    /// The bindings of `tree`, with the plain imports of `records` that the survey calls sole.
    pub(in crate::survey) fn of(
        (module, bound): (&'a str, &'a Bound),
        binders: &'a Binders,
        records: &[&Record<ImportFact>],
        (sole, ambiguous): (&HashSet<String>, &HashSet<String>),
    ) -> Self {
        let names = bound.names();
        let mut imports = HashMap::new();
        for record in records {
            let data = record.payload().data();
            let id = record.fact_id().as_str();
            if data.source_module.as_str() != module
                || !sole.contains(id)
                || ambiguous.contains(id)
                || data.under_type_checking
                || !data.module_level_import
            {
                continue;
            }
            let Some(binding) = &data.binding else {
                continue;
            };
            let target = data.target_module.as_str();
            let found = match &data.symbol {
                Some(symbol) => Import::Name(format!("{target}.{symbol}")),
                // `import a.b` binds `a`, so only a plain `import a` or an alias names the target.
                None if binding == target || binding != first_part(target) => {
                    Import::Module(target.to_owned())
                }
                None => continue,
            };
            imports.insert(binding.clone(), found);
        }
        Names {
            module,
            bound,
            names,
            binders,
            imports,
        }
    }

    /// The binding of the expression `root` or `root.attribute`, where `hidden` are the names that
    /// the enclosing class body and the type parameters bind.
    pub(in crate::survey) fn binding(&self, expr: &Expr, hidden: &Hidden<'_>) -> Binding {
        match expr {
            Expr::Name(node) => self.name(node.id.as_str(), hidden),
            Expr::Attribute(node) => match &*node.value {
                Expr::Name(root) => self.attribute(root.id.as_str(), node.attr.as_str(), hidden),
                _ => unproven(Unproven::Dotted),
            },
            _ => unproven(Unproven::Dotted),
        }
    }

    fn attribute(&self, root: &str, attribute: &str, hidden: &Hidden<'_>) -> Binding {
        match self.name_import(root, hidden) {
            Ok(Import::Module(module)) => Binding::Imported {
                target: format!("{module}.{attribute}"),
            },
            Ok(Import::Name(_)) => unproven(Unproven::Dotted),
            Err(cause) => unproven(cause),
        }
    }

    pub(super) fn name(&self, name: &str, hidden: &Hidden<'_>) -> Binding {
        if let Some(cause) = hidden.cause(name) {
            return unproven(cause);
        }
        if self.bound.opaque {
            return unproven(Unproven::StarImport);
        }
        match self.bound.kind(name) {
            Some(
                Kind::Callable | Kind::Value | Kind::BuiltinGeneric(_) | Kind::Call | Kind::Other,
            ) => Binding::Defined {
                definition_id: None,
                target: format!("{}.{name}", self.module),
            },
            Some(Kind::Import) => match self.imports.get(name) {
                Some(Import::Name(target)) => Binding::Imported {
                    target: target.clone(),
                },
                _ => unproven(Unproven::UnreadImport),
            },
            None if self.names.contains(name) => unproven(Unproven::NotSole),
            None if builtin_roles::has(name, Role::WRITTEN_TYPE)
                && self.binders.builtin_visible(name) =>
            {
                Binding::Builtin {
                    target: name.to_owned(),
                }
            }
            None => unproven(Unproven::Unbound),
        }
    }

    /// The one plain import that `name` reads, or the cause that there is none.
    fn name_import(&self, name: &str, hidden: &Hidden<'_>) -> Result<&Import, Unproven> {
        if let Some(cause) = hidden.cause(name) {
            return Err(cause);
        }
        if self.bound.opaque {
            return Err(Unproven::StarImport);
        }
        match self.bound.kind(name) {
            Some(Kind::Import) => self.imports.get(name).ok_or(Unproven::UnreadImport),
            None if self.names.contains(name) => Err(Unproven::NotSole),
            Some(_) => Err(Unproven::Dotted),
            None => Err(Unproven::Unbound),
        }
    }
}

fn unproven(cause: Unproven) -> Binding {
    Binding::Unproven { cause }
}

#[cfg(test)]
mod tests {
    use archkeel_facts::type_shape::{Binding, Unproven};
    use ruff_python_ast::Expr;
    use std::collections::HashSet;

    use super::{Bound, Names};
    use crate::survey::binders::Binders;

    fn binding_of(source: &str, name: &str) -> Binding {
        let module = crate::test_module(source, 14);
        let binders = Binders::of(&module.tree);
        let bound = Bound::of(&module.tree.body);
        let names = Names::of(
            ("app.probe", &bound),
            &binders,
            &[],
            (&HashSet::new(), &HashSet::new()),
        );
        let expr: Expr = *ruff_python_parser::parse_expression(name)
            .expect("an expression")
            .into_syntax()
            .body;
        names.binding(&expr, &super::Hidden::default())
    }

    #[test]
    fn a_star_import_withholds_every_name_also_a_builtin() {
        let cause = Binding::Unproven {
            cause: Unproven::StarImport,
        };
        assert_eq!(binding_of("from x import *\n", "int"), cause);
        assert_eq!(binding_of("from x import *\nclass A: ...\n", "A"), cause);
    }

    #[test]
    fn a_builtin_is_proven_only_when_nothing_binds_it() {
        let proven = Binding::Builtin {
            target: "int".to_owned(),
        };
        assert_eq!(binding_of("class A: ...\n", "int"), proven);
        assert_eq!(
            binding_of("def f():\n    global int\n    int = 1\n", "int"),
            Binding::Unproven {
                cause: Unproven::NotSole
            }
        );
    }

    #[test]
    fn a_name_that_is_no_builtin_class_is_unbound() {
        assert_eq!(
            binding_of("x = 1\n", "len"),
            Binding::Unproven {
                cause: Unproven::Unbound
            }
        );
    }
}
