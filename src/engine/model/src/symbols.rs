// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The symbol table of a reply (AD-512): the modules, the symbols and their members as entities,
//! and the call, reference, base and construction sites as edges.
//!
//! Reference engine: `ir/source_graph.py` `_source_entities`, `_symbol`, `_attribute_entities`
//! and `_relationships` at release 4.0.1. The table names no language: the kinds are the entity
//! kinds of the contract. A record that 4.0.1 refuses (`ValueError`) makes the table broken, and
//! a broken table decides nothing (`Symbols::broken`).

use std::collections::{HashMap, HashSet};

use archkeel_contract::{EntityKind, ModifierKind, ParameterKind};
use archkeel_contract::{ResolutionKind, VisibilityBasis, VisibilityKind};
use archkeel_facts::data::{CallableData, ClassData, ValueData};
use archkeel_facts::nested::{DefinitionContext, Parameter, VisibilityDetail};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::{ClassKind, MethodKind, Status, SymbolCategory};
use archkeel_facts::{FactData, Record, SymbolFact};

mod inventory;
#[path = "symbols_types.rs"]
mod types;
pub(crate) use inventory::BaseReceipt;
pub use types::{Edge, Entity, Param, Receiver, Signature, Visibility};

/// The symbol table of one reply.
#[derive(Debug, Default)]
pub struct Symbols {
    pub(crate) entities: Vec<Entity>,
    pub(crate) edges: Vec<Edge>,
    /// The entities of each qualified name, in the order of the table.
    pub(crate) by_name: HashMap<String, Vec<usize>>,
    /// The entities that a site name resolves to (`by_name` of `_relationships`): each entity
    /// but the scope of a site without its declaration.
    pub(crate) lookup: HashMap<String, Vec<usize>>,
    pub(crate) by_id: HashMap<String, usize>,
    /// Base resolution and owner stability by class.
    pub(crate) bases: HashMap<String, BaseReceipt>,
    /// The member inventories of each class, by the id of the class (AD-747).
    inventories: HashMap<String, Vec<crate::symbol_inventory::Inventory>>,
    /// Modules with an unread macro-call symbol (`visibility_detail.basis == "macro_call"`).
    macro_call_modules: HashSet<String>,
    /// Why 4.0.1 refuses these records, when it does.
    pub(crate) broken: Option<String>,
}

/// The id of the entity of a module.
pub fn module_id(name: &str) -> String {
    format!("module:{name}")
}

impl Symbols {
    /// Name a refusal of 4.0.1; the first one stays.
    pub(crate) fn refuse(&mut self, why: &str) {
        self.broken.get_or_insert_with(|| why.to_owned());
    }

    /// Add an entity to the table and to its name.
    pub(crate) fn push(&mut self, entity: Entity) {
        self.insert(entity, true);
    }

    /// Add an entity to the table; a site name resolves to it when `resolvable`.
    pub(crate) fn insert(&mut self, entity: Entity, resolvable: bool) {
        if self.by_id.contains_key(&entity.id) {
            self.refuse(&format!("duplicate symbol id: {}", entity.id));
            return;
        }
        let index = self.entities.len();
        if resolvable {
            self.lookup
                .entry(entity.name.clone())
                .or_default()
                .push(index);
        }
        self.by_name
            .entry(entity.name.clone())
            .or_default()
            .push(index);
        self.by_id.insert(entity.id.clone(), index);
        self.entities.push(entity);
    }

    /// The ids of an entity and of each of its lexical parents (`_ancestors`).
    pub fn ancestors(&self, id: &str) -> Vec<String> {
        let mut result = Vec::new();
        let mut next = Some(id.to_owned());
        while let Some(current) = next {
            let Some(found) = self.get(&current) else {
                break;
            };
            if result.contains(&current) {
                break;
            }
            next = found.parent.clone();
            result.push(current);
        }
        result
    }

    /// The indexes of the entities that a site name `name` resolves to.
    pub(crate) fn resolving(&self, name: &str) -> Vec<usize> {
        self.lookup.get(name).cloned().unwrap_or_default()
    }

    /// The indexes of every entity named `name`.
    pub(crate) fn matching(&self, name: &str) -> Vec<usize> {
        self.by_name.get(name).cloned().unwrap_or_default()
    }

    /// Definitions with this qualified name, without references to the name.
    pub fn definitions(&self, name: &str) -> impl Iterator<Item = &Entity> {
        self.by_name
            .get(name)
            .into_iter()
            .flatten()
            .filter_map(|index| self.entities.get(*index))
            .filter(|entity| entity.defined)
    }

    /// The entity with the id `id`.
    pub fn get(&self, id: &str) -> Option<&Entity> {
        self.by_id.get(id).map(|index| &self.entities[*index])
    }

    /// The ids of the entities that a site name `name` resolves to.
    pub(crate) fn named(&self, name: &str) -> Vec<String> {
        self.lookup.get(name).map_or_else(Vec::new, |found| {
            found
                .iter()
                .map(|index| self.entities[*index].id.clone())
                .collect()
        })
    }

    /// The parent of a symbol without a lexical parent id: the one definition of its `parent`
    /// name, else its module.
    fn named_parent(
        &mut self,
        record: &Record<SymbolFact>,
        ids_of: &HashMap<&str, Vec<&str>>,
    ) -> Option<String> {
        let parents = parent_name(record.payload())
            .and_then(|name| ids_of.get(name))
            .map_or(&[][..], Vec::as_slice);
        if parents.len() > 1 {
            self.refuse("an ambiguous lexical parent has no definition id");
        }
        match parents.first() {
            Some(id) => Some((*id).to_owned()),
            None => record.payload().fields().module.flatten().map(module_id),
        }
    }

    /// True when the module holds an unread macro-call symbol whose expansion was not fully named.
    pub(crate) fn has_macro_call(&self, module: &str) -> bool {
        self.macro_call_modules.contains(module)
    }

    /// Add the entities of the symbol records.
    pub(crate) fn symbols(&mut self, records: &[Record<SymbolFact>]) {
        let mut declared_attrs: HashSet<(&str, &str)> = HashSet::new();
        let mut ids_of: HashMap<&str, Vec<&str>> = HashMap::new();
        for record in records {
            if let SymbolFact::Class(data) = record.payload() {
                let owner = record.fact_id().as_str();
                declared_attrs.extend(
                    data.attribute_declarations
                        .iter()
                        .map(|attr| (attr.definition_id.as_str(), owner)),
                );
            }
            if let Some(name) = record.payload().fields().qualified_name {
                ids_of
                    .entry(name)
                    .or_default()
                    .push(record.fact_id().as_str());
            }
            if visibility_basis(record.payload()) == Some("macro_call") {
                self.macro_call_modules.extend(
                    record
                        .payload()
                        .fields()
                        .module
                        .flatten()
                        .map(str::to_owned),
                );
            }
        }
        for record in records {
            if is_declared_class_attribute(&declared_attrs, record) {
                continue;
            }
            let Some(mut entity) = symbol(record) else {
                self.refuse("a symbol record has no entity kind");
                continue;
            };
            let lexical = match record.payload() {
                SymbolFact::Class(data) => data.lexical_parent_id.clone(),
                SymbolFact::Function(data) | SymbolFact::Method(data) => {
                    data.lexical_parent_id.clone()
                }
                _ => value(record.payload()).and_then(|data| nullable(&data.lexical_parent_id)),
            };
            entity.parent = match lexical {
                Some(id) => Some(id.as_str().to_owned()),
                None => self.named_parent(record, &ids_of),
            };
            let members = match record.payload() {
                SymbolFact::Class(data) => {
                    let inventories = crate::symbol_inventory::Inventory::all(data);
                    self.inventories.insert(entity.id.clone(), inventories);
                    let mut members = attributes(record, data, &entity);
                    let found = evidence(&record.evidence_ids);
                    let listed = crate::symbol_inventory::unrecorded(data);
                    members.extend(listed.map(|row| entity.listed(row, found.clone())));
                    members
                }
                _ => Vec::new(),
            };
            self.push(entity);
            for member in members {
                self.push(member);
            }
        }
        // A module that the reply does not have is no parent (`module_ids.get`).
        for index in 0..self.entities.len() {
            let parent = self.entities[index].parent.clone();
            if parent.is_some_and(|id| id.starts_with("module:") && !self.by_id.contains_key(&id)) {
                self.entities[index].parent = None;
            }
        }
    }
}

/// True when an attribute record duplicates an attribute entity emitted by its owning class.
fn is_declared_class_attribute(
    declared: &HashSet<(&str, &str)>,
    record: &Record<SymbolFact>,
) -> bool {
    let SymbolFact::Attribute(data) = record.payload() else {
        return false;
    };
    let Nullable::Value(parent) = &data.lexical_parent_id else {
        return false;
    };
    declared.contains(&(record.fact_id().as_str(), parent.as_str()))
}

/// A closed contract value of a recorded word, or `None` for a word outside it.
pub(crate) fn parse<T: serde::de::DeserializeOwned>(word: &str) -> Option<T> {
    use serde::de::IntoDeserializer;
    let deserializer: serde::de::value::StrDeserializer<'_, serde::de::value::Error> =
        word.into_deserializer();
    T::deserialize(deserializer).ok()
}

pub(crate) fn nullable<T: Clone>(value: &Nullable<T>) -> Option<T> {
    match value {
        Nullable::Value(value) => Some(value.clone()),
        Nullable::Absent | Nullable::Null => None,
    }
}

/// `_visibility`: an unknown word is an unknown visibility, which decides nothing.
pub(crate) fn visibility(detail: Option<&VisibilityDetail>, spelling: Option<&str>) -> Visibility {
    match detail {
        None => Visibility {
            kind: VisibilityKind::Unknown,
            basis: VisibilityBasis::Unknown,
            spelling: spelling.map(str::to_owned),
        },
        Some(detail) => Visibility {
            kind: parse(&detail.kind).unwrap_or(VisibilityKind::Unknown),
            basis: parse(&detail.basis).unwrap_or(VisibilityBasis::Unknown),
            spelling: Some(detail.spelling.clone()),
        },
    }
}

pub(crate) fn evidence(ids: &[archkeel_facts::ids::EvidenceId]) -> Vec<String> {
    ids.iter().map(|id| id.as_str().to_owned()).collect()
}

/// The qualified name of the lexical parent that a record names.
fn parent_name(data: &SymbolFact) -> Option<&str> {
    match data {
        SymbolFact::Class(data) => data.parent.as_deref(),
        SymbolFact::Function(data) | SymbolFact::Method(data) => data.parent.as_deref(),
        other => value(other).and_then(|data| data.parent.as_deref()),
    }
}

fn value(data: &SymbolFact) -> Option<&ValueData> {
    match data {
        SymbolFact::Constant(data)
        | SymbolFact::TypeAlias(data)
        | SymbolFact::Binding(data)
        | SymbolFact::Alias(data)
        | SymbolFact::DynamicBinding(data)
        | SymbolFact::StaticConstant(data)
        | SymbolFact::Macro(data)
        | SymbolFact::Attribute(data) => Some(data),
        SymbolFact::Class(_) | SymbolFact::Function(_) | SymbolFact::Method(_) => None,
    }
}

fn visibility_basis(data: &SymbolFact) -> Option<&str> {
    match data {
        SymbolFact::Class(d) => Some(&d.visibility_detail.basis),
        SymbolFact::Function(d) | SymbolFact::Method(d) => Some(&d.visibility_detail.basis),
        other => value(other).map(|d| d.visibility_detail.basis.as_str()),
    }
}

/// `_symbol`: the entity kind of a record, or `None` when the model has no kind for it.
fn kind(record: &Record<SymbolFact>) -> Option<EntityKind> {
    let category = match record.payload() {
        SymbolFact::Class(data) => Some(data.symbol_category),
        SymbolFact::Function(data) | SymbolFact::Method(data) => Some(data.symbol_category),
        other => value(other).and_then(|data| data.symbol_category),
    };
    let kind = match category {
        Some(SymbolCategory::Macro) => EntityKind::Macro,
        Some(SymbolCategory::Attribute) => EntityKind::Attribute,
        Some(SymbolCategory::Class) => EntityKind::Class,
        Some(SymbolCategory::Constant) => EntityKind::Constant,
        Some(SymbolCategory::DynamicBinding) => EntityKind::Binding,
        Some(SymbolCategory::Function) => EntityKind::Function,
        Some(SymbolCategory::Method) => EntityKind::Method,
        Some(SymbolCategory::TypeAlias) => EntityKind::TypeAlias,
        None => match record.payload() {
            SymbolFact::StaticConstant(_) => EntityKind::Constant,
            // Re-export aliases (Python `__all__` / `as X`, TypeScript `export { X }`) are module bindings,
            // not unknown kinds that invalidate the whole symbol table.
            SymbolFact::DynamicBinding(_) | SymbolFact::Alias(_) => EntityKind::Binding,
            SymbolFact::Macro(_) => EntityKind::Macro,
            other => parse(other.kind().as_str())?,
        },
    };
    let class_kind = match record.payload() {
        SymbolFact::Class(data) => data.class_kind,
        _ => None,
    };
    Some(match (kind, class_kind) {
        (EntityKind::Class, Some(ClassKind::Protocol)) => EntityKind::Interface,
        (EntityKind::Class, Some(ClassKind::Enum)) => EntityKind::Enum,
        (EntityKind::Class, Some(ClassKind::Mixin)) => EntityKind::Mixin,
        _ => kind,
    })
}

fn symbol(record: &Record<SymbolFact>) -> Option<Entity> {
    let kind = kind(record)?;
    let fields = record.payload().fields();
    let mut entity = Entity::named(
        record.fact_id().as_str().to_owned(),
        kind,
        fields.qualified_name.unwrap_or_default(),
        evidence(&record.evidence_ids),
    );
    let (detail, contexts) = match record.payload() {
        SymbolFact::Class(data) => class(&mut entity, data),
        SymbolFact::Function(data) | SymbolFact::Method(data) => callable(&mut entity, data),
        other => {
            let data = value(other)?;
            entity.alias_gap = data.alias_gap;
            entity.annotation = nullable(&data.annotation);
            entity.annotation_shape.clone_from(&data.annotation_shape);
            entity.literal_type.clone_from(&data.literal_type);
            if kind == EntityKind::Binding {
                entity.initializer = nullable(&data.initializer);
            }
            (&data.visibility_detail, data.definition_contexts.as_ref())
        }
    };
    entity.visibility = visibility(Some(detail), None);
    entity.conditional = contexts.is_some_and(|found| !found.is_empty());
    Some(entity)
}

type Detail<'d> = (&'d VisibilityDetail, Option<&'d Vec<DefinitionContext>>);

fn class<'d>(entity: &mut Entity, data: &'d ClassData) -> Detail<'d> {
    if data.mixin_capable == Some(true) {
        entity.modifiers.push(ModifierKind::Mixin);
    }
    if data.frozen_object == Some(true) {
        entity.modifiers.push(ModifierKind::Frozen);
    }
    (&data.visibility_detail, data.definition_contexts.as_ref())
}

fn callable<'d>(entity: &mut Entity, data: &'d CallableData) -> Detail<'d> {
    if data.is_async == Some(true) {
        entity.modifiers.push(ModifierKind::Async);
    }
    match data.method_kind {
        Some(MethodKind::Static) => entity.modifiers.push(ModifierKind::Static),
        Some(MethodKind::Class) => entity.modifiers.push(ModifierKind::Class),
        _ => {}
    }
    entity.annotation = nullable(&data.annotation);
    entity.receiver = receiver(entity.kind, data);
    entity.member_binding_static = data.source_member_binding_static;
    if data.signature_complete != Some(false) {
        entity.signature = Some(Signature {
            parameters: data.parameters.iter().map(param).collect(),
            returns: data.returns.clone(),
            returns_shape: data.returns_shape.clone(),
        });
    }
    (&data.visibility_detail, data.definition_contexts.as_ref())
}

/// The receiver that the collector measured: from the entity kind and the method kind it states. Nothing is
/// inferred from a parameter name.
fn receiver(kind: EntityKind, data: &CallableData) -> Receiver {
    match (kind, data.method_kind) {
        (EntityKind::Function, _) | (EntityKind::Method, Some(MethodKind::Static)) => {
            Receiver::None
        }
        (
            EntityKind::Method,
            Some(MethodKind::Instance | MethodKind::Class | MethodKind::Constructor),
        ) => match &data.receiver_parameter {
            Nullable::Value(name) => Receiver::Parameter(name.clone()),
            Nullable::Absent | Nullable::Null => Receiver::NotMeasured,
        },
        _ => Receiver::NotMeasured,
    }
}

fn param(item: &Parameter) -> Param {
    let kind = parse(&item.kind).unwrap_or(ParameterKind::Unknown);
    let starred = matches!(kind, ParameterKind::Varargs | ParameterKind::Kwargs);
    Param {
        name: if starred {
            item.name.trim_start_matches('*').to_owned()
        } else {
            item.name.clone()
        },
        annotation: item.annotation.clone(),
        shape: item.shape.clone(),
        kind,
        default: item.default.clone(),
        default_known: item.default_known,
    }
}

/// `_attribute_entities`: the declared attributes of a class; a name of `enum_members` of an
/// enum is an enum literal.
fn attributes(record: &Record<SymbolFact>, data: &ClassData, owner: &Entity) -> Vec<Entity> {
    let literals: &[String] = match (owner.kind, &data.enum_members) {
        (EntityKind::Enum, Some(members)) => members,
        _ => &[],
    };
    data.attribute_declarations
        .iter()
        .map(|field| {
            let literal = literals.contains(&field.name);
            let mut found = evidence(&field.evidence_ids);
            if found.is_empty() {
                found = evidence(&record.evidence_ids);
            }
            let kind = if literal {
                EntityKind::EnumLiteral
            } else {
                EntityKind::Attribute
            };
            let name = format!("{}.{}", owner.name, field.name);
            let mut member =
                Entity::named(field.definition_id.as_str().to_owned(), kind, &name, found);
            member.parent = Some(owner.id.clone());
            member.visibility = visibility(Some(&field.visibility), None);
            member.annotation = field.annotation.clone();
            member.annotation_shape.clone_from(&field.shape);
            member.inferred_builtin_type = field.inferred_builtin_type.clone();
            if field.is_static == Some(true) && !literal {
                member.modifiers.push(ModifierKind::Static);
            }
            member.member_binding_static = data.source_member_owner_static;
            member.conditional = owner.conditional;
            member
        })
        .collect()
}

/// The resolution of a recorded status, or `None` when 4.0.1 has none for it.
pub(crate) fn resolution(status: Status) -> Option<ResolutionKind> {
    match status {
        Status::Resolved => Some(ResolutionKind::Resolved),
        Status::PartiallyResolved => Some(ResolutionKind::Partial),
        Status::Unresolved => Some(ResolutionKind::Unresolved),
        Status::Unknown | Status::Decided => None,
    }
}
