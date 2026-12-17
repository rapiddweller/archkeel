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
use crate::survey::{
    binders::Binders,
    class_writes::ClassWrites,
    imports::{Collected, ModuleBinding},
};
use archkeel_facts::envelope::Target;
use archkeel_facts::ids::{EvidenceId, FactId};
use archkeel_facts::{FactData, ImportFact, Record, SymbolFact};
use ruff_python_ast::{Expr, Stmt};

use super::super::{
    found::{top_level, AliasOperand, Found},
    operands::{self, Need},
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

type Imports = HashMap<String, HashMap<String, Imported>>;
type Bindings = HashMap<String, HashMap<String, ModuleBinding>>;

#[derive(Clone)]
pub(super) struct Imported {
    pub target: String,
    pub direct: Option<FactId>,
    reexport: Option<ModuleBinding>,
}

/// Follow intra-part re-export chains (`pkg.__init__` -> `pkg.sub:sym`) up to bounded depth.
fn resolve_reexports(imports: &mut Imports, bindings: &Bindings) {
    let snapshot = imports.clone();
    for import in imports.values_mut().flat_map(|map| map.values_mut()) {
        follow_reexport_chain(&snapshot, bindings, import);
    }
}

fn follow_reexport_chain(snapshot: &Imports, bindings: &Bindings, import: &mut Imported) {
    let mut visited = HashSet::new();
    for _ in 0..8 {
        if !visited.insert(import.target.clone()) {
            break;
        }
        let Some((module, name)) = import.target.rsplit_once('.') else {
            break;
        };
        // A terminal import can name a module or an external type without a scanned symbol.
        if let Some(binding) = bindings.get(module).and_then(|map| map.get(name)) {
            if let ModuleBinding::ExternalSymbol(target) = binding {
                import.target.clone_from(target);
            }
            import.direct = None;
            import.reexport = Some(binding.clone());
            break;
        }
        let Some(next) = snapshot.get(module).and_then(|m| m.get(name)) else {
            break;
        };
        import.target.clone_from(&next.target);
        import.direct = None;
    }
}

/// The symbols of every module by qualified name, and the plain imports that bring one.
pub(crate) struct Context<'a> {
    binders: HashMap<&'a str, &'a Binders>,
    pub symbols: HashMap<String, Sym>,
    /// For each importing module: the name that a plain import binds to the qualified name.
    pub(super) imports: Imports,
    pub(super) module_bindings: Bindings,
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
    /// The module-level symbols of `found` and the sole plain imports.
    pub(in crate::survey) fn collect(
        (modules, binders): (&'a [Module], &'a [Binders]),
        (found, project): (&[Found<'_>], &Project),
        imports: &Collected,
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
        index.collect_imports(imports, (targets, written));
        resolve_reexports(&mut index.imports, &index.module_bindings);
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
        imports: &Collected,
        (targets, written): (&[Target], &HashSet<String>),
    ) {
        let target_map: HashMap<&FactId, &Target> = targets
            .iter()
            .map(|target| (target.import_id(), target))
            .collect();
        for record in &imports.records {
            let data = record.payload().data();
            let Some(binding_name) = imports.sole_binding(record) else {
                continue;
            };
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
                        Imported {
                            target: format!("{}.{symbol}", data.target_module.as_str()),
                            direct,
                            reexport: None,
                        },
                    );
            }
            let Some(target) = target else {
                continue;
            };
            if matches!(target, Target::Local { module, .. } if written.contains(module.as_str())) {
                continue;
            }
            let Some(binding) = imports.module_binding(record, target) else {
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
        if let Some(import) = self.imports.get(module).and_then(|map| map.get(name)) {
            return Some((import.target.clone(), self.symbols.get(&import.target)?));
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

    pub(in crate::survey::declared) fn collection_head(&self, target: &str, role: Need) -> bool {
        // Check the written head here. An unrelated namespace read can veto propagation, not this import.
        operands::collections().any(|(path, kind)| {
            path == target
                && kind.supports(role)
                && path
                    .rsplit_once('.')
                    .is_some_and(|(_, name)| !self.writes.can_write(name))
        })
    }

    pub(in crate::survey::declared) fn named_type(
        &self,
        name: &str,
        module: &str,
        hidden: &HashSet<String>,
        operand: Option<AliasOperand<'_>>,
    ) -> Option<TypeRef> {
        if hidden.contains(crate::module::first_part(name)) {
            return None;
        }
        let alias = operand.is_some();
        let mut scope = module;
        let mut path = name;
        loop {
            let (head, tail) = type_path(path);
            let binding = self
                .module_bindings
                .get(scope)
                .and_then(|map| map.get(head))
                .or_else(|| {
                    self.imports
                        .get(scope)?
                        .get(head)?
                        .reexport
                        .as_ref()
                        .filter(|_| alias)
                });
            match (binding, tail) {
                (Some(ModuleBinding::LocalModule(owner)), Some(tail)) => {
                    let full = format!("{owner}.{tail}");
                    let (prefix, _) = crate::names::packages(&full)
                        .filter(|p| p.len() >= owner.len())
                        .filter_map(|p| self.binders.get_key_value(p))
                        .last()?;
                    scope = prefix;
                    path = tail.get(scope.len() - owner.len()..)?;
                }
                (Some(ModuleBinding::ExternalModule(owner)), Some(tail)) => {
                    return external_type(format!("{owner}.{tail}"));
                }
                (Some(ModuleBinding::ExternalSymbol(owner)), Some(tail)) if alias => {
                    external_type(owner.clone())?;
                    return external_type(format!("{owner}.{tail}"));
                }
                (Some(ModuleBinding::ExternalSymbol(target)), None) => {
                    return external_type(target.clone())
                }
                (None, _) => break,
                _ => return None,
            }
            // Only alias operands can continue through another exported module.
            if !alias {
                break;
            }
        }
        let (head, tail) = type_path(path);
        let Some((target, sym)) = self.resolve(head, scope, &HashSet::new()) else {
            return self.builtin(module, name).map(TypeRef::Builtin);
        };
        if let Some(nested) = tail {
            let name = format!("{target}.{nested}");
            return (operand.is_some_and(|op| op.role == Need::Leaf)
                && sym.class
                && self.names.contains_key(&name))
            .then_some(TypeRef::Named(name));
        }
        if sym.class {
            if operand.is_some_and(|op| op.role != Need::Leaf) {
                return None;
            }
        } else {
            let operand = operand?;
            if sym.alias_candidate {
                operand.deps.push((target.clone(), operand.role));
            } else if !operand.proof.value(&target)?.supports(operand.role) {
                return None;
            }
        }
        Some(TypeRef::Named(target))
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
