// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Symbol-member, return-annotation, and module-import index across scanned Python modules.

use std::collections::{HashMap, HashSet};

use super::member_annotations::{
    container_element_expr, external_type, qualified_name, type_path, TypeRef, MAPPING_OWNERS,
};
use crate::module::builtin_roles::{self, Role};
use crate::module::Module;
use crate::survey::{binders::Binders, class_writes::ClassWrites};
use archkeel_facts::data::ImportData;
use archkeel_facts::envelope::Target;
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::{FactData, ImportFact, Record, SymbolFact};
use ruff_python_ast::{Expr, Stmt};

use super::super::{
    found::{top_level, Found},
    Project,
};

/// What a name of the module body is, for a site.
pub(crate) struct Sym {
    pub(in crate::survey) plain_class: bool,
    alias_candidate: bool,
    pub class: bool,
    pub(super) default_instance: bool,
    pub function: bool,
    pub(super) direct_function: Option<FactId>,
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
    pub(super) class_reads: HashSet<String>,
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
            class_reads: HashSet::new(),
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
                alias_candidate: matches!(record.payload(), SymbolFact::TypeAlias(_)),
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
                let stable = data.source_member_binding_static == Some(true);
                if !stable && !project.written_owners.contains(parent) {
                    return;
                }
                if !stable && self.writes.can_write(&data.name) {
                    self.class_reads.insert(data.qualified_name.clone());
                    return;
                }
                let names = self.names.entry(parent.clone()).or_default();
                names.insert(data.name.clone());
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
    pub(super) fn annotation(
        &self,
        expr: &Expr,
        module: &str,
        hidden: &HashSet<String>,
    ) -> Result<TypeRef, &'static str> {
        if let Expr::Subscript(sub) = expr {
            let head = self.annotation(&sub.value, module, hidden)?;
            let mapping = |owner| match sub.slice.as_tuple_expr().map(|t| t.elts.as_slice()) {
                Some([_, value]) => Ok(TypeRef::Mapping {
                    owner,
                    value: self.annotation(value, module, hidden).ok().map(Box::new),
                }),
                _ => Err("mapping annotation lacks a key and value pair"),
            };
            let kind = match head {
                TypeRef::Builtin("dict") => return mapping("builtins.dict".to_owned()),
                TypeRef::Builtin(kind @ ("tuple" | "list" | "set" | "frozenset")) => kind,
                TypeRef::External(name) => match name.rsplit_once('.') {
                    Some((
                        module @ ("typing" | "collections.abc"),
                        class @ ("Mapping" | "MutableMapping"),
                    )) => {
                        MAPPING_OWNERS
                            .into_iter()
                            .chain([module, class])
                            .all(|dep| self.writes.intact(dep))
                            .then_some(())
                            .ok_or("mapping library integrity is not proven")?;
                        return mapping(name);
                    }
                    Some(("typing" | "collections.abc", "Sequence")) => "Sequence",
                    Some(("typing" | "collections.abc", "Iterable")) => "Iterable",
                    _ => return Err("unsupported external container annotation"),
                },
                _ => return Err("unsupported container annotation"),
            };
            // `list[Any]` still identifies list operations, but not operations on an item.
            let element =
                container_element_expr(kind, &sub.slice).ok_or("no uniform element type")?;
            return Ok(TypeRef::Container {
                kind,
                elem: self.annotation(element, module, hidden).ok().map(Box::new),
            });
        }
        qualified_name(expr)
            .and_then(|name| self.named_type(&name, module, hidden, None))
            .ok_or("annotation has no unique concrete type binding")
    }

    pub(in crate::survey::declared) fn named_type(
        &self,
        name: &str,
        module: &str,
        hidden: &HashSet<String>,
        mut alias_deps: Option<&mut Vec<String>>,
    ) -> Option<TypeRef> {
        let (head, tail) = type_path(name);
        if hidden.contains(head) {
            return None;
        }
        let alias = alias_deps.is_some();
        let mut local = |(target, sym): (String, &Sym), nested: Option<&str>| {
            if let Some(path) = nested {
                let name = format!("{target}.{path}");
                return (alias && sym.class && self.names.contains_key(&name))
                    .then_some(TypeRef::Named(name));
            }
            if sym.alias_candidate {
                alias_deps.as_mut()?.push(target.clone());
            } else if !sym.class {
                return None;
            }
            Some(TypeRef::Named(target))
        };
        let bindings = self.module_bindings.get(module);
        if let Some(tail) = tail {
            return match bindings.and_then(|map| map.get(head)) {
                Some(ModuleBinding::LocalModule(owner)) => {
                    let full = format!("{owner}.{tail}");
                    let owner = crate::names::packages(&full)
                        .filter(|p| p.len() >= owner.len() && self.binders.contains_key(*p))
                        .last()?;
                    let path = full.strip_prefix(owner)?.strip_prefix('.')?;
                    let (key, nested) = type_path(path);
                    local(self.resolve(key, owner, &HashSet::new())?, nested)
                }
                Some(ModuleBinding::ExternalModule(owner)) => {
                    external_type(format!("{owner}.{tail}"))
                }
                Some(ModuleBinding::ExternalSymbol(owner)) if alias => {
                    external_type(owner.clone())?;
                    external_type(format!("{owner}.{tail}"))
                }
                None if alias => local(self.resolve(head, module, hidden)?, Some(tail)),
                _ => None,
            };
        }
        if let Some(symbol) = self.resolve(head, module, hidden) {
            return local(symbol, None);
        }
        if let Some(kind) = self.builtin(module, head) {
            return Some(TypeRef::Builtin(kind));
        }
        match bindings?.get(head)? {
            ModuleBinding::ExternalSymbol(ext) => external_type(ext.clone()),
            _ => None,
        }
    }

    // Use the original expression in its declaring scope. Never reparse a rendered signature.
    fn index_annotations(&mut self, module: &Module, found: &Found<'_>) {
        for source in &found.sources {
            let Some(expr) = source.node.returns.as_deref() else {
                continue;
            };
            if let Ok(ty) = self.annotation(expr, &module.name, &source.annotation_hidden) {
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
                        .ok()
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

    pub(super) fn non_local_name(&self, module: &str, id: &str, binders: &Binders) -> bool {
        if crate::survey::call_count::builtin(id)
            && binders.builtin_visible(id)
            && self
                .imports
                .get(module)
                .is_none_or(|map| !map.contains_key(id))
        {
            return true;
        }
        matches!(
            self.module_bindings.get(module).and_then(|map| map.get(id)),
            Some(ModuleBinding::ExternalSymbol(_))
        )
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
