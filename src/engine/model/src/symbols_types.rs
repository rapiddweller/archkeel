// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Observed symbol table data types owned by `symbols`.

use std::collections::BTreeMap;

use archkeel_contract::{EntityKind, ModifierKind, ParameterKind, RelationshipKind};
use archkeel_contract::{ResolutionKind, VisibilityBasis, VisibilityKind};
use archkeel_facts::ids::FactId;
use archkeel_facts::type_shape::TypeShape;

use crate::symbol_inventory::Inventory;

/// The visibility of an entity, as the record states it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visibility {
    /// The observed visibility.
    pub kind: VisibilityKind,
    /// How the record establishes the visibility.
    pub basis: VisibilityBasis,
    /// The visibility spelling in the source.
    pub spelling: Option<String>,
}

/// One parameter of an operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Param {
    /// The name in the declaration.
    pub name: String,
    /// The written type annotation.
    pub annotation: Option<String>,
    /// The written type as the collector's tree.
    pub shape: Option<TypeShape>,
    /// The calling convention of the parameter.
    pub kind: ParameterKind,
    /// The written default expression.
    pub default: Option<String>,
    /// Whether the record establishes the presence or absence of a default.
    pub default_known: bool,
    /// Whether the collector proves that a caller can omit this argument.
    pub omittable: Option<bool>,
}

/// The recorded signature of an operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    /// The parameters in declaration order.
    pub parameters: Vec<Param>,
    /// The written return annotation.
    pub returns: Option<String>,
    /// The written return type as the collector's tree.
    pub returns_shape: Option<TypeShape>,
}

/// What the collector measured about the receiver of a callable (its first parameter, when it has one).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Receiver {
    /// The collector does not state it: nothing is known about the first parameter.
    NotMeasured,
    /// The callable has no receiver: a plain function or a static method.
    None,
    /// The named parameter is the receiver (an instance method or a class method).
    Parameter(String),
}

/// One observed entity: a module, a symbol, a member, a binding or a referenced name.
#[derive(Clone, Debug)]
pub struct Entity {
    /// The identity of the observed entity.
    pub id: String,
    /// The recorded entity kind.
    pub kind: EntityKind,
    /// The binding evidence missing from a written alias.
    pub alias_gap: Option<archkeel_facts::vocab::AliasGap>,
    /// The qualified name.
    pub name: String,
    /// The id of the lexical parent entity.
    pub parent: Option<String>,
    /// False for a name that a site refers to and no record defines.
    pub defined: bool,
    /// The visibility of the entity.
    pub visibility: Visibility,
    /// The recorded signature of an operation.
    pub signature: Option<Signature>,
    /// The measured receiver of a callable.
    pub receiver: Receiver,
    /// The type the collector measured from a literal, separate from a written annotation.
    pub literal_type: Option<String>,
    /// The written annotation.
    pub annotation: Option<String>,
    /// The written annotation as the collector's tree.
    pub annotation_shape: Option<TypeShape>,
    /// A proved built-in type and the written names that resolve to built-in types.
    pub inferred_builtin_type: Option<(String, BTreeMap<String, String>)>,
    /// The written type of a resolved constructor.
    pub inferred_type: Option<String>,
    /// The recorded modifiers.
    pub modifiers: Vec<ModifierKind>,
    /// The definition lies under control flow (`definition_contexts`).
    pub conditional: bool,
    /// Whether the producer can rule out replacement of a written member.
    pub member_binding_static: Option<bool>,
    /// The written initializer expression.
    pub initializer: Option<String>,
    /// The evidence locations of the entity.
    pub evidence: Vec<String>,
}

impl Entity {
    /// The members that only an analyzer lists for this class. They have no definition.
    pub(crate) fn listed(&self, inventory: &Inventory) -> Vec<Self> {
        let names = inventory.listed.iter().flatten();
        let members = names.map(|short| {
            let id = format!("member:{}:{short}", self.id);
            let name = format!("{}.{short}", self.name);
            let mut member = Self::named(id, inventory.kinds[0], &name, self.evidence.clone());
            member.defined = false;
            member.parent = Some(self.id.clone());
            member
        });
        members.collect()
    }

    /// Whether this entity is the defined symbol with the given fact id.
    pub fn has_fact_id(&self, id: &FactId) -> bool {
        self.defined && !id.as_str().is_empty() && self.id == id.as_str()
    }
}

/// One observed site: a directed edge between two entities.
#[derive(Clone, Debug)]
pub struct Edge {
    /// Producer diagnosis, independent of the model's target resolution.
    pub reason: Option<String>,
    /// The site fact, when this edge comes from a site record.
    pub fact_id: Option<String>,
    /// The relationship that the site names.
    pub kind: RelationshipKind,
    /// The source entity ID.
    pub source: String,
    /// The one target of a resolved site.
    pub target: Option<String>,
    /// The named targets of a partial site.
    pub candidates: Vec<String>,
    /// True when the producer states that the site has no other target than the candidates.
    pub exhaustive: bool,
    /// The written member of a value whose classes are not completely known.
    pub open_member: Option<String>,
    /// How the site identifies its target.
    pub resolution: ResolutionKind,
    /// The evidence locations of the site.
    pub evidence: Vec<String>,
}

impl Entity {
    /// A defined entity without metadata.
    pub(crate) fn named(id: String, kind: EntityKind, name: &str, evidence: Vec<String>) -> Self {
        Entity {
            id,
            kind,
            alias_gap: None,
            name: name.to_owned(),
            parent: None,
            defined: true,
            visibility: Visibility {
                kind: VisibilityKind::Unknown,
                basis: VisibilityBasis::Unknown,
                spelling: None,
            },
            signature: None,
            receiver: Receiver::NotMeasured,
            annotation: None,
            annotation_shape: None,
            inferred_builtin_type: None,
            literal_type: None,
            inferred_type: None,
            modifiers: Vec::new(),
            conditional: false,
            member_binding_static: None,
            initializer: None,
            evidence,
        }
    }
}
