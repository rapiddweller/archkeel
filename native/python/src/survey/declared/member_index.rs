// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Symbol-member, return-annotation, and module-import index across scanned Python modules.

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::ImportData;
use archkeel_facts::envelope::Target;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};
use archkeel_facts::nested::ResultBinding;
use archkeel_facts::{FactData, ImportFact, Record, SymbolFact};
use ruff_python_ast::{Expr, Stmt, StmtClassDef};

use super::super::found::Found;
use super::super::reader::Reader;
use super::super::scope::Stored;
use crate::module::Module;
use crate::survey::binders::Binders;

/// True when `call` invokes a plain unshadowed builtin or imported stdlib/external callable.
pub(super) fn is_unshadowed_non_local_call(
    (call, dead): (&ruff_python_ast::ExprCall, bool),
    (module, hidden): (&str, &HashSet<String>),
    binders: &Binders,
    index: &MemberIndex,
    imports: &HashMap<String, HashMap<String, (String, Option<FactId>)>>,
    has_local_sym: bool,
) -> bool {
    if dead || has_local_sym {
        return false;
    }
    let Expr::Name(name) = &*call.func else {
        return false;
    };
    let id = name.id.as_str();
    if hidden.contains(id) {
        return false;
    }
    if crate::survey::call_count::builtin(id)
        && binders.builtin_visible(id)
        && imports.get(module).is_none_or(|map| !map.contains_key(id))
    {
        return true;
    }
    matches!(
        index
            .module_bindings
            .get(module)
            .and_then(|map| map.get(id)),
        Some(ModuleBinding::ExternalSymbol(_))
    )
}

/// What a name of the module body is, for a site.
pub(crate) struct Sym {
    pub class: bool,
    pub function: bool,
    pub(super) direct_function: Option<FactId>,
}

/// True for a record whose name is the module and one part: a class, function or value.
pub(super) fn top_level(record: &Record<SymbolFact>) -> bool {
    let fields = record.data.fields();
    let (Some(name), Some(Some(module))) = (fields.qualified_name, fields.module) else {
        return false;
    };
    name.strip_prefix(module)
        .and_then(|rest| rest.strip_prefix('.'))
        .is_some_and(|rest| !rest.contains('.'))
}

pub(super) fn direct_import(
    original: &Record<ImportFact>,
    local: &HashMap<&FactId, &ModuleName>,
) -> Option<FactId> {
    let ImportFact::Import(data) = &original.data else {
        return None;
    };
    (data.module_level_import
        && data.symbols_known
        && data.source_binding_unique == Some(true)
        && local.get(&original.id) == Some(&&data.target_module))
    .then(|| original.id.clone())
}

/// Follow intra-part re-export chains (`pkg.__init__` -> `pkg.sub:sym`) up to bounded depth.
pub(super) fn resolve_reexports(
    imports: &mut HashMap<String, HashMap<String, (String, Option<FactId>)>>,
) {
    let snapshot: HashMap<String, HashMap<String, String>> = imports
        .iter()
        .map(|(module, map)| {
            (
                module.clone(),
                map.iter()
                    .map(|(binding, (target, _))| (binding.clone(), target.clone()))
                    .collect(),
            )
        })
        .collect();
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

fn follow_reexport_chain(
    snapshot: &HashMap<String, HashMap<String, String>>,
    start: &str,
) -> String {
    let mut current = start.to_owned();
    let mut visited = HashSet::new();
    for _ in 0..8 {
        if !visited.insert(current.clone()) {
            break;
        }
        let Some((mod_name, sym_name)) = current.rsplit_once('.') else {
            break;
        };
        let Some(next) = snapshot.get(mod_name).and_then(|m| m.get(sym_name)) else {
            break;
        };
        current = next.clone();
    }
    current
}

/// The binding that `name = A()` stores.
pub(super) fn result_binding(
    reader: &mut Reader<'_, '_>,
    source_id: &str,
    item: &Stored<'_>,
) -> ResultBinding {
    let crate::module::Location { line, column, .. } = reader.module.location(item.statement);
    let id = stable_id(
        "BIND",
        &[
            Part::Text(source_id),
            Part::Text(item.name),
            Part::Number(line),
            Part::Number(column),
        ],
    );
    ResultBinding {
        annotation: item.annotation.clone(),
        inferred_type: None,
        definition_contexts: Vec::new(),
        evidence_ids: vec![EvidenceId::new(reader.evidence(item.statement))],
        id: FactId::new(id),
        initializer: item.initializer.clone(),
        name: item.name.to_owned(),
        target_kind: "name".to_owned(),
    }
}

/// Resolved Python receiver or variable type for deterministic member lookups.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum TypeRef {
    Named(String),
    Builtin(&'static str),
    External(String),
    Container {
        kind: &'static str,
        elem: Box<TypeRef>,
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

/// Indexed member, return-type, and import-module facts across all scanned modules.
#[derive(Default)]
pub(super) struct MemberIndex {
    pub module_bindings: HashMap<String, HashMap<String, ModuleBinding>>,
    pub function_returns: HashMap<String, (String, String)>,
    pub class_methods: HashMap<String, HashMap<String, Option<(String, String)>>>,
    pub class_attributes: HashMap<String, HashSet<String>>,
    pub class_field_types: HashMap<String, HashMap<String, (String, String)>>,
    pub unconstructible: HashSet<String>,
}

impl MemberIndex {
    /// Collect module bindings, class methods, declared attributes, and return annotations.
    pub(super) fn collect(
        found: &[Found<'_>],
        records: &[Record<ImportFact>],
        (sole, ambiguous): (&HashSet<String>, &HashSet<String>),
        (targets, written): (&[Target], &HashSet<String>),
    ) -> Self {
        let mut index = Self::default();
        for module in found {
            for record in &module.records {
                index.index_record(record, written);
            }
        }
        index.collect_imports(records, (sole, ambiguous), targets);
        index
    }

    fn index_record(&mut self, record: &Record<SymbolFact>, written: &HashSet<String>) {
        match &record.data {
            SymbolFact::Function(data) => {
                if let Some(ret) = &data.returns {
                    self.function_returns.insert(
                        data.qualified_name.clone(),
                        (ret.clone(), data.module.as_str().to_owned()),
                    );
                }
            }
            SymbolFact::Class(data) => self.index_class_symbol(data, written),
            SymbolFact::Method(data) => {
                let Some(parent) = &data.parent else {
                    return;
                };
                if data.name == "__new__" {
                    self.unconstructible.insert(parent.clone());
                }
                let ret = data
                    .returns
                    .as_ref()
                    .map(|ret| (ret.clone(), data.module.as_str().to_owned()));
                self.class_methods
                    .entry(parent.clone())
                    .or_default()
                    .insert(data.name.clone(), ret);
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
        let attrs = self
            .class_attributes
            .entry(data.qualified_name.clone())
            .or_default();
        let fields = self
            .class_field_types
            .entry(data.qualified_name.clone())
            .or_default();
        let mod_name = data.module.as_str();
        for attr in &data.attribute_declarations {
            attrs.insert(attr.name.clone());
            if let Some(ann) = &attr.annotation {
                fields.insert(attr.name.clone(), (ann.clone(), mod_name.to_owned()));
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
        targets: &[Target],
    ) {
        let target_map: HashMap<&FactId, &Target> = targets
            .iter()
            .map(|target| (target.import_id(), target))
            .collect();
        for record in records {
            let data = record.data.data();
            let id = record.id.as_str();
            if !sole.contains(id) || ambiguous.contains(id) || data.under_type_checking {
                continue;
            }
            let Some(binding_name) = &data.binding else {
                continue;
            };
            let Some(target) = target_map.get(&record.id).copied() else {
                continue;
            };
            let Some(binding) = module_binding_from_import(data, binding_name, target) else {
                continue;
            };
            self.module_bindings
                .entry(data.source_module.as_str().to_owned())
                .or_default()
                .insert(binding_name.clone(), binding);
        }
    }

    /// Record type annotations of class-body fields (such as `tuple[Line, ...]`) from ASTs.
    pub(super) fn attach_class_fields(
        &mut self,
        modules: &[Module],
        known_classes: &HashSet<String>,
    ) {
        for module in modules {
            self.attach_module_class_fields(module, known_classes);
        }
    }

    fn attach_module_class_fields(&mut self, module: &Module, known_classes: &HashSet<String>) {
        for stmt in &module.tree.body {
            let Stmt::ClassDef(class_def) = stmt else {
                continue;
            };
            let qualname = format!("{}.{}", module.name, class_def.name.as_str());
            if !known_classes.contains(&qualname) {
                continue;
            }
            let fields = self.class_field_types.entry(qualname).or_default();
            collect_class_body_fields(module, class_def, fields);
        }
    }

    /// Resolve a string-encoded annotation `text` inside `decl_mod` to a deterministic `TypeRef`.
    pub(super) fn resolve_type_text(
        &self,
        text: &str,
        decl_mod: &str,
        hidden: &HashSet<String>,
        symbols: &HashMap<String, Sym>,
        imports: &HashMap<String, HashMap<String, (String, Option<FactId>)>>,
    ) -> Option<TypeRef> {
        let trimmed = text.trim();
        if let Some((kind, elem_text)) = split_container_annotation(trimmed) {
            let elem = self.resolve_type_text(elem_text, decl_mod, hidden, symbols, imports)?;
            return Some(TypeRef::Container {
                kind,
                elem: Box::new(elem),
            });
        }
        if let Some((prefix, attr)) = trimmed.rsplit_once('.') {
            let resolved_prefix = self.resolve_dotted_module(prefix, decl_mod, hidden)?;
            let full = format!("{resolved_prefix}.{attr}");
            if symbols.get(&full).is_some_and(|sym| sym.class) {
                return Some(TypeRef::Named(full));
            }
            return Some(TypeRef::External(full));
        }
        self.resolve_type_name(trimmed, decl_mod, hidden, symbols, imports)
    }

    fn resolve_dotted_module(
        &self,
        prefix: &str,
        decl_mod: &str,
        hidden: &HashSet<String>,
    ) -> Option<String> {
        let mut parts = prefix.split('.');
        let head = parts.next()?;
        if hidden.contains(head) {
            return None;
        }
        let mut resolved = match self.module_bindings.get(decl_mod)?.get(head)? {
            ModuleBinding::LocalModule(m) | ModuleBinding::ExternalModule(m) => m.clone(),
            ModuleBinding::ExternalSymbol(_) => return None,
        };
        for seg in parts {
            resolved.push('.');
            resolved.push_str(seg);
        }
        Some(resolved)
    }

    pub(super) fn resolve_type_name(
        &self,
        name: &str,
        decl_mod: &str,
        hidden: &HashSet<String>,
        symbols: &HashMap<String, Sym>,
        imports: &HashMap<String, HashMap<String, (String, Option<FactId>)>>,
    ) -> Option<TypeRef> {
        if hidden.contains(name) {
            return None;
        }
        if let Some(builtin) = builtin_type_name(name) {
            return Some(TypeRef::Builtin(builtin));
        }
        let own = format!("{decl_mod}.{name}");
        if symbols.get(&own).is_some_and(|sym| sym.class) {
            return Some(TypeRef::Named(own));
        }
        if let Some((target, _)) = imports.get(decl_mod).and_then(|map| map.get(name)) {
            if symbols.get(target).is_some_and(|sym| sym.class) {
                return Some(TypeRef::Named(target.clone()));
            }
        }
        if let Some(ModuleBinding::ExternalSymbol(ext)) = self
            .module_bindings
            .get(decl_mod)
            .and_then(|map| map.get(name))
        {
            return Some(TypeRef::External(ext.clone()));
        }
        None
    }
}

pub(super) fn builtin_type_name(name: &str) -> Option<&'static str> {
    [
        "str", "int", "float", "bool", "bytes", "list", "dict", "tuple", "set",
    ]
    .into_iter()
    .find(|&kind| kind == name)
}

pub(super) fn container_kind(name: &str) -> Option<&'static str> {
    ["list", "tuple", "set", "frozenset", "Sequence", "Iterable"]
        .into_iter()
        .find(|&kind| kind == name)
}

pub(super) fn split_container_annotation(text: &str) -> Option<(&'static str, &str)> {
    let (head, inner) = text.trim().split_once('[')?;
    let inner = inner.strip_suffix(']')?.trim();
    let kind = container_kind(head.trim().rsplit('.').next()?)?;
    let elem = if kind == "tuple" {
        inner.strip_suffix(", ...")?.trim()
    } else if inner.contains(',') {
        return None;
    } else {
        inner
    };
    Some((kind, elem))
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

fn collect_class_body_fields(
    module: &Module,
    class_def: &StmtClassDef,
    fields: &mut HashMap<String, (String, String)>,
) {
    for member in &class_def.body {
        let Stmt::AnnAssign(assign) = member else {
            continue;
        };
        let Expr::Name(name) = &*assign.target else {
            continue;
        };
        if fields.contains_key(name.id.as_str()) {
            continue;
        }
        if let Some(ann) = module.source_of(&*assign.annotation) {
            fields.insert(name.id.to_string(), (ann.to_owned(), module.name.clone()));
        }
    }
}
