// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Symbol-member, return-annotation, and module-import index across scanned Python modules.

use std::collections::{HashMap, HashSet};

use crate::module::builtin_roles::{self, Role};
use crate::module::Module;
use crate::survey::{binders::Binders, class_writes::ClassWrites};
use archkeel_facts::data::ImportData;
use archkeel_facts::envelope::Target;
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::{FactData, ImportFact, Record, SymbolFact};
use ruff_python_ast::{Expr, Stmt};

use super::super::{found::Found, Project};

const MAPPING_OWNERS: [&str; 5] = [
    "Mapping",
    "collections.abc",
    "_collections_abc",
    "abc",
    "ABCMeta",
];

/// What a name of the module body is, for a site.
pub(crate) struct Sym {
    pub(in crate::survey) plain_class: bool,
    pub(in crate::survey::declared) type_alias: bool,
    pub class: bool,
    pub(super) default_instance: bool,
    pub function: bool,
    pub(super) direct_function: Option<FactId>,
}

/// True for a record whose name is the module and one part: a class, function or value.
fn top_level(record: &Record<SymbolFact>) -> bool {
    let fields = record.payload().fields();
    let (Some(name), Some(Some(module))) = (fields.qualified_name, fields.module) else {
        return false;
    };
    name.strip_prefix(module)
        .and_then(|rest| rest.strip_prefix('.'))
        .is_some_and(|rest| !rest.contains('.'))
}

type Imports = HashMap<String, HashMap<String, (String, Option<FactId>)>>;

/// Follow intra-part re-export chains (`pkg.__init__` -> `pkg.sub:sym`) up to bounded depth.
fn resolve_reexports(imports: &mut Imports) {
    let snapshot = imports.clone();
    for map in imports.values_mut() {
        for (target, direct) in map.values_mut() {
            let resolved = follow_reexport_chain(&snapshot, target);
            if resolved != *target {
                *target = resolved;
                *direct = None;
            }
        }
    }
}

fn follow_reexport_chain(snapshot: &Imports, start: &str) -> String {
    let mut current = start.to_owned();
    let mut visited = HashSet::new();
    for _ in 0..8 {
        if !visited.insert(current.clone()) {
            break;
        }
        let Some((mod_name, sym_name)) = current.rsplit_once('.') else {
            break;
        };
        let Some((next, _)) = snapshot.get(mod_name).and_then(|m| m.get(sym_name)) else {
            break;
        };
        current = next.clone();
    }
    current
}

/// Resolved Python receiver or variable type for deterministic member lookups.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum TypeRef {
    Named(String),
    Builtin(&'static str),
    External(String),
    Mapping {
        owner: String,
        value: Option<Box<TypeRef>>,
    },
    Container {
        kind: &'static str,
        elem: Option<Box<TypeRef>>,
    },
    ExternalResult(String),
}

/// How an `import` / `from ... import ...` binds a module or external symbol in one module.
#[derive(Clone, Debug)]
pub(super) enum ModuleBinding {
    LocalModule(String),
    ExternalModule(String),
    ExternalSymbol(String),
}

/// The symbols of every module by qualified name, and the plain imports that bring one.
pub(crate) struct Context<'a> {
    binders: HashMap<&'a str, &'a Binders>,
    pub symbols: HashMap<String, Sym>,
    /// For each importing module: the name that a plain import binds to the qualified name.
    pub(super) imports: Imports,
    pub(super) module_bindings: HashMap<String, HashMap<String, ModuleBinding>>,
    pub(super) process_runs: HashMap<String, HashMap<String, EvidenceId>>,
    pub(super) returns: HashMap<String, TypeRef>,
    pub(super) names: HashMap<String, HashSet<String>>,
    pub(super) instance_reads: HashSet<String>,
    pub(super) fields: HashMap<String, HashMap<String, TypeRef>>,
    pub(super) writes: &'a ClassWrites,
    pub(super) unconstructible: HashSet<String>,
}

impl<'a> Context<'a> {
    /// The module-level symbols of `found` and the sole plain imports of `records`
    /// (`sole` and `ambiguous` are the sets of the survey).
    pub(crate) fn collect(
        (modules, binders): (&'a [Module], &'a [Binders]),
        (found, project): (&[Found<'_>], &Project),
        records: &[Record<ImportFact>],
        (sole, ambiguous): (&HashSet<String>, &HashSet<String>),
        (targets, written): (&[Target], &HashSet<String>),
        writes: &'a ClassWrites,
    ) -> Self {
        let mut index = Self {
            writes,
            binders: modules
                .iter()
                .map(|m| m.name.as_str())
                .zip(binders)
                .collect(),
            symbols: HashMap::new(),
            imports: HashMap::new(),
            module_bindings: HashMap::new(),
            process_runs: HashMap::new(),
            returns: HashMap::new(),
            names: HashMap::new(),
            fields: HashMap::new(),
            instance_reads: HashSet::new(),
            unconstructible: HashSet::new(),
        };
        for module in found {
            for record in &module.records {
                index.index_record(record, written, project);
            }
        }
        index.collect_imports(records, (sole, ambiguous), (targets, written));
        resolve_reexports(&mut index.imports);
        for item in found {
            let module = &modules[item.index];
            index.index_annotations(module, item);
            index.index_constructors(module);
        }
        index
    }

    fn index_constructors(&mut self, module: &Module) {
        // An imported writer can change the allocator or class through an alias.
        let writer = self.writes.writer_aliases.contains_key(&module.name);
        for stmt in &module.tree.body {
            let Stmt::ClassDef(node) = stmt else { continue };
            let target = format!("{}.{}", module.name, node.name);
            if let Some(sym) = self.symbols.get_mut(&target) {
                sym.default_instance = !writer && sym.class && self.writes.preserves_instance(node);
            }
        }
    }

    fn index_record(
        &mut self,
        record: &Record<SymbolFact>,
        written: &HashSet<String>,
        project: &Project,
    ) {
        if top_level(record) {
            let Some(name) = record.payload().fields().qualified_name else {
                return;
            };
            let (class, function, direct_function) = match record.payload() {
                SymbolFact::Class(_) => (true, false, None),
                SymbolFact::Function(data) => (
                    false,
                    true,
                    (data.source_binding_unique == Some(true)
                        && !written.contains(data.module.as_str()))
                    .then(|| record.fact_id().clone()),
                ),
                _ => (false, false, None),
            };
            let sym = Sym {
                plain_class: class && project.plain_class(name, self.writes),
                type_alias: matches!(record.payload(), SymbolFact::TypeAlias(_)),
                default_instance: false,
                class,
                function,
                direct_function,
            };
            self.symbols.insert(name.to_owned(), sym);
        }
        match record.payload() {
            SymbolFact::Class(data) => self.index_class_symbol(data, written),
            SymbolFact::Method(data) => {
                let Some(parent) = &data.parent else {
                    return;
                };
                if data.name == "__new__" {
                    self.unconstructible.insert(parent.clone());
                }
                if data.source_member_binding_static != Some(true) {
                    return;
                }
                self.names
                    .entry(parent.clone())
                    .or_default()
                    .insert(data.name.clone());
            }
            _ => {}
        }
    }

    fn index_class_symbol(
        &mut self,
        data: &archkeel_facts::data::ClassData,
        written: &HashSet<String>,
    ) {
        if written.contains(data.module.as_str()) {
            self.unconstructible.insert(data.qualified_name.clone());
        }
        let attrs = self.names.entry(data.qualified_name.clone()).or_default();
        for attr in &data.attribute_declarations {
            if attr.is_static != Some(false) {
                attrs.insert(attr.name.clone());
            } else if !self.writes.can_write(&attr.name) && !written.contains(data.module.as_str())
            {
                self.instance_reads
                    .insert(format!("{}.{}", data.qualified_name, attr.name));
            }
        }
        if let Some(literals) = &data.enum_members {
            attrs.extend(literals.iter().cloned());
        }
    }

    fn collect_imports(
        &mut self,
        records: &[Record<ImportFact>],
        (sole, ambiguous): (&HashSet<String>, &HashSet<String>),
        (targets, written): (&[Target], &HashSet<String>),
    ) {
        let target_map: HashMap<&FactId, &Target> = targets
            .iter()
            .map(|target| (target.import_id(), target))
            .collect();
        for record in records {
            let data = record.payload().data();
            let Some(binding_name) = &data.binding else {
                continue;
            };
            let id = record.fact_id().as_str();
            if !sole.contains(id) || ambiguous.contains(id) || data.under_type_checking {
                continue;
            }
            let target = target_map.get(record.fact_id()).copied();
            if let Some(symbol) = data
                .symbol
                .as_ref()
                .filter(|_| !written.contains(data.target_module.as_str()))
            {
                let direct = (matches!(record.payload(), ImportFact::Import(_)) && data.module_level_import && data.symbols_known
                    && data.source_binding_unique == Some(true)
                    && matches!(target, Some(Target::Local { module, .. }) if module == &data.target_module))
                    .then(|| record.fact_id().clone());
                self.imports
                    .entry(data.source_module.as_str().to_owned())
                    .or_default()
                    .insert(
                        binding_name.clone(),
                        (format!("{}.{symbol}", data.target_module.as_str()), direct),
                    );
            }
            let Some(target) = target else {
                continue;
            };
            if matches!(target, Target::Local { module, .. } if written.contains(module.as_str())) {
                continue;
            }
            let Some(binding) = module_binding_from_import(data, binding_name, target) else {
                continue;
            };
            super::process_launch::remember(&mut self.process_runs, record, target);
            self.module_bindings
                .entry(data.source_module.as_str().to_owned())
                .or_default()
                .insert(binding_name.clone(), binding);
        }
    }

    /// The qualified name and the symbol that `name` means in `module`, unless `hidden` has it.
    pub(in crate::survey) fn resolve(
        &self,
        name: &str,
        module: &str,
        hidden: &HashSet<String>,
    ) -> Option<(String, &Sym)> {
        if hidden.contains(name) {
            return None;
        }
        // A sole import may also have an alias record on the public facade.
        // Only the resolved import identifies the defining class.
        if let Some((target, _)) = self.imports.get(module).and_then(|map| map.get(name)) {
            return Some((target.clone(), self.symbols.get(target)?));
        }
        let own = format!("{module}.{name}");
        self.symbols.get(&own).map(|sym| (own, sym))
    }
}

impl Context<'_> {
    // Use the original expression in its declaring scope. Never reparse a rendered signature.
    fn index_annotations(&mut self, module: &Module, found: &Found<'_>) {
        for source in &found.sources {
            let Some(expr) = source.node.returns.as_deref() else {
                continue;
            };
            if let Some(ty) = self.annotation(expr, &module.name, &source.annotation_hidden) {
                self.returns.insert(source.qualname.clone(), ty);
            }
        }
        for class in &found.fields {
            self.names
                .entry(class.owner.clone())
                .or_default()
                .extend(class.annotations.iter().map(|(name, _)| (*name).to_owned()));
            let fields = class
                .annotations
                .iter()
                .filter_map(|&(name, expr)| {
                    self.annotation(expr, &module.name, &class.hidden)
                        .map(|ty| (name.to_owned(), ty))
                })
                .collect();
            self.fields.insert(class.owner.clone(), fields);
        }
    }

    pub(super) fn builtin(&self, module: &str, name: &str) -> Option<&'static str> {
        let builtin = builtin_roles::named(Role::VALUE_CALL).find(|&n| n == name)?;
        self.binders
            .get(module)?
            .builtin_visible(name)
            .then_some(builtin)
    }

    pub(super) fn annotation(
        &self,
        expr: &Expr,
        module: &str,
        hidden: &HashSet<String>,
    ) -> Option<TypeRef> {
        if let Expr::Subscript(sub) = expr {
            let head = self.annotation(&sub.value, module, hidden)?;
            let mapping = |owner| match sub.slice.as_tuple_expr()?.elts.as_slice() {
                [_, value] => Some(TypeRef::Mapping {
                    owner,
                    value: self.annotation(value, module, hidden).map(Box::new),
                }),
                _ => None,
            };
            let kind = match head {
                TypeRef::Builtin("dict") => return mapping("builtins.dict".to_owned()),
                TypeRef::Builtin(kind @ ("tuple" | "list" | "set" | "frozenset")) => kind,
                TypeRef::External(name) => match name.rsplit_once('.')? {
                    (
                        module @ ("typing" | "collections.abc"),
                        class @ ("Mapping" | "MutableMapping"),
                    ) => {
                        MAPPING_OWNERS
                            .into_iter()
                            .chain([module, class])
                            .all(|dep| self.writes.intact(dep))
                            .then_some(())?;
                        return mapping(name);
                    }
                    ("typing" | "collections.abc", "Sequence") => "Sequence",
                    ("typing" | "collections.abc", "Iterable") => "Iterable",
                    _ => return None,
                },
                _ => return None,
            };
            // `list[Any]` still identifies list operations, but not operations on an item.
            let element = container_element_expr(kind, &sub.slice)?;
            return Some(TypeRef::Container {
                kind,
                elem: self.annotation(element, module, hidden).map(Box::new),
            });
        }
        // A quoted forward reference is text, not a proven binding.
        let name = qualified_name(expr)?;
        let (head, tail) = name
            .split_once('.')
            .map_or((name.as_str(), None), |(h, t)| (h, Some(t)));
        if hidden.contains(head) {
            return None;
        }
        if let Some(tail) = tail {
            return match self.module_bindings.get(module)?.get(head)? {
                ModuleBinding::LocalModule(owner) => {
                    let full = format!("{owner}.{tail}");
                    let (owner, key) = full.rsplit_once('.')?;
                    let (target, sym) = self.resolve(key, owner, &HashSet::new())?;
                    sym.class.then_some(TypeRef::Named(target))
                }
                ModuleBinding::ExternalModule(owner) => external_type(format!("{owner}.{tail}")),
                ModuleBinding::ExternalSymbol(_) => None,
            };
        }
        if let Some((target, sym)) = self.resolve(head, module, hidden) {
            return sym.class.then_some(TypeRef::Named(target));
        }
        if let Some(kind) = self.builtin(module, head) {
            return Some(TypeRef::Builtin(kind));
        }
        match self.module_bindings.get(module)?.get(head)? {
            ModuleBinding::ExternalSymbol(ext) => external_type(ext.clone()),
            _ => None,
        }
    }
}

fn external_type(name: String) -> Option<TypeRef> {
    (!matches!(name.as_str(), "typing.Any" | "typing_extensions.Any"))
        .then_some(TypeRef::External(name))
}

fn qualified_name(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Name(name) => Some(name.id.to_string()),
        Expr::Attribute(attr) => {
            let mut prefix = qualified_name(&attr.value)?;
            prefix.push('.');
            prefix.push_str(attr.attr.as_str());
            Some(prefix)
        }
        _ => None,
    }
}

fn container_element_expr<'a>(kind: &'static str, slice: &'a Expr) -> Option<&'a Expr> {
    if kind != "tuple" {
        return Some(slice);
    }
    match slice.as_tuple_expr()?.elts.as_slice() {
        [elem, Expr::EllipsisLiteral(_)] => Some(elem),
        _ => None,
    }
}

fn module_binding_from_import(
    data: &ImportData,
    binding_name: &str,
    target: &Target,
) -> Option<ModuleBinding> {
    match (&data.symbol, target) {
        (None, Target::Local { module, .. }) => {
            let target_mod = data.target_module.as_str();
            let bound = if target_mod.contains('.')
                && binding_name == target_mod.split('.').next().unwrap_or("")
            {
                binding_name.to_owned()
            } else {
                module.as_str().to_owned()
            };
            Some(ModuleBinding::LocalModule(bound))
        }
        (None, Target::Builtin { name, .. }) => Some(ModuleBinding::ExternalModule(name.clone())),
        (None, Target::External { package, .. }) => {
            let mod_name = if data.target_module.as_str().is_empty() {
                package.as_str().to_owned()
            } else {
                data.target_module.as_str().to_owned()
            };
            Some(ModuleBinding::ExternalModule(mod_name))
        }
        (Some(symbol), Target::Builtin { .. } | Target::External { .. }) => {
            let full = format!("{}.{symbol}", data.target_module.as_str());
            Some(ModuleBinding::ExternalSymbol(full))
        }
        (Some(_), Target::Local { .. }) | (_, Target::Unresolved { .. }) => None,
    }
}
