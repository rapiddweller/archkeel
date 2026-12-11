// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Preserve the written presence of optional UML fields in a directory node.

use serde::ser::{Error, SerializeMap, SerializeSeq};
use serde::{Serialize, Serializer};

use crate::error::{invalid, Parsed};
use crate::json::{field, has, Json, Object};
use crate::model_uml::{
    Entity, Parameter, Relationship, Signature, Target, TargetScope, Visibility,
};
use crate::read::object;

macro_rules! presence {
    ($name:ident { $($field:ident),* $(,)? }) => {
        #[derive(Clone, Debug, PartialEq, Eq)]
        struct $name { $($field: bool),* }
        impl $name {
            fn read(item: &Object) -> Self {
                Self { $($field: has(item, stringify!($field))),* }
            }
        }
    };
}

presence!(TargetFields {
    entities,
    relationships,
    scopes
});
presence!(EntityFields {
    parent_id,
    visibility,
    signature,
    annotation,
    modifiers,
    presence,
    responsibilities,
    evidence_ids,
    provenance,
    record_ids,
    definition_contexts,
    initializer,
    file_path
});
presence!(VisibilityFields {
    kind,
    basis,
    spelling
});
presence!(SignatureFields {
    parameters,
    returns
});
presence!(ParameterFields {
    annotation,
    kind,
    default,
    default_known
});
presence!(RelationshipFields {
    target_id,
    resolution,
    candidate_ids,
    expression,
    evidence_ids,
    provenance,
    record_ids,
    candidate_count,
    candidates_truncated,
    reason,
    through,
    decided_by
});
presence!(ScopeFields {
    entity_kinds,
    relationship_kinds
});

#[derive(Clone, Debug, PartialEq, Eq)]
struct EntityPresence {
    fields: EntityFields,
    visibility: Option<VisibilityFields>,
    signature: Option<SignaturePresence>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SignaturePresence {
    fields: SignatureFields,
    parameters: Vec<ParameterFields>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UmlPresence {
    fields: TargetFields,
    entities: Vec<EntityPresence>,
    relationships: Vec<RelationshipFields>,
    scopes: Vec<ScopeFields>,
}

fn items<'a>(item: &'a Object, key: &str) -> Parsed<&'a [Json]> {
    match field(item, key) {
        None => Ok(&[]),
        Some(Json::Array(items)) => Ok(items),
        _ => Err(invalid(format!("uml.{key} must be an array"))),
    }
}

fn signature(raw: &Json) -> Parsed<SignaturePresence> {
    let item = object(raw, "signature")?;
    Ok(SignaturePresence {
        fields: SignatureFields::read(item),
        parameters: items(item, "parameters")?
            .iter()
            .map(|raw| object(raw, "parameter").map(ParameterFields::read))
            .collect::<Parsed<_>>()?,
    })
}

fn entity(raw: &Json) -> Parsed<EntityPresence> {
    let item = object(raw, "entity")?;
    Ok(EntityPresence {
        fields: EntityFields::read(item),
        visibility: field(item, "visibility")
            .map(|raw| object(raw, "visibility").map(VisibilityFields::read))
            .transpose()?,
        signature: field(item, "signature")
            .filter(|raw| !matches!(raw, Json::Null))
            .map(signature)
            .transpose()?,
    })
}

pub(crate) fn read(raw: &Json) -> Parsed<UmlPresence> {
    let item = object(raw, "uml")?;
    Ok(UmlPresence {
        fields: TargetFields::read(item),
        entities: items(item, "entities")?
            .iter()
            .map(entity)
            .collect::<Parsed<_>>()?,
        relationships: items(item, "relationships")?
            .iter()
            .map(|raw| object(raw, "relationship").map(RelationshipFields::read))
            .collect::<Parsed<_>>()?,
        scopes: items(item, "scopes")?
            .iter()
            .map(|raw| object(raw, "scope").map(ScopeFields::read))
            .collect::<Parsed<_>>()?,
    })
}

macro_rules! entries {
    ($map:ident, $value:expr, $presence:expr; $($field:ident),* $(,)?) => {
        $(if $presence.$field {
            $map.serialize_entry(stringify!($field), &$value.$field)?;
        })*
    };
}

struct Paired<'a, T, P>(&'a [T], &'a [P]);

trait Document<P> {
    type View<'a>: Serialize
    where
        Self: 'a,
        P: 'a;
    fn document<'a>(&'a self, presence: &'a P) -> Self::View<'a>;
}

impl<T: Document<P>, P> Serialize for Paired<'_, T, P> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0.len() != self.1.len() {
            return Err(S::Error::custom("UML field presence does not match values"));
        }
        let mut sequence = serializer.serialize_seq(Some(self.0.len()))?;
        for (value, presence) in self.0.iter().zip(self.1) {
            sequence.serialize_element(&value.document(presence))?;
        }
        sequence.end()
    }
}

pub(crate) struct UmlDocument<'a>(pub(crate) &'a Target, pub(crate) &'a UmlPresence);

impl Serialize for UmlDocument<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let (target, presence) = (self.0, self.1);
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("schema_version", &target.schema_version)?;
        if presence.fields.entities {
            map.serialize_entry("entities", &Paired(&target.entities, &presence.entities))?;
        }
        if presence.fields.relationships {
            map.serialize_entry(
                "relationships",
                &Paired(&target.relationships, &presence.relationships),
            )?;
        }
        if presence.fields.scopes {
            map.serialize_entry("scopes", &Paired(&target.scopes, &presence.scopes))?;
        }
        map.end()
    }
}

struct EntityDocument<'a>(&'a Entity, &'a EntityPresence);
impl Document<EntityPresence> for Entity {
    type View<'a> = EntityDocument<'a>;
    fn document<'a>(&'a self, presence: &'a EntityPresence) -> Self::View<'a> {
        EntityDocument(self, presence)
    }
}
impl Serialize for EntityDocument<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let (value, presence) = (self.0, self.1);
        let fields = &presence.fields;
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("id", &value.id)?;
        map.serialize_entry("kind", &value.kind)?;
        map.serialize_entry("qualified_name", &value.qualified_name)?;
        map.serialize_entry("language", &value.language)?;
        entries!(map, value, fields; parent_id, annotation, modifiers, presence, responsibilities,
            evidence_ids, provenance, record_ids, definition_contexts, initializer, file_path);
        if fields.visibility {
            let metadata = presence
                .visibility
                .as_ref()
                .ok_or_else(|| S::Error::custom("missing visibility presence"))?;
            map.serialize_entry(
                "visibility",
                &VisibilityDocument(&value.visibility, metadata),
            )?;
        }
        if fields.signature {
            match (&value.signature, &presence.signature) {
                (Some(signature), Some(metadata)) => {
                    map.serialize_entry("signature", &SignatureDocument(signature, metadata))?
                }
                (None, None) => map.serialize_entry("signature", &Option::<()>::None)?,
                _ => return Err(S::Error::custom("signature presence does not match value")),
            }
        }
        map.end()
    }
}

struct VisibilityDocument<'a>(&'a Visibility, &'a VisibilityFields);
impl Serialize for VisibilityDocument<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        entries!(map, self.0, self.1; kind, basis, spelling);
        map.end()
    }
}

struct SignatureDocument<'a>(&'a Signature, &'a SignaturePresence);
impl Serialize for SignatureDocument<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        if self.1.fields.parameters {
            map.serialize_entry(
                "parameters",
                &Paired(&self.0.parameters, &self.1.parameters),
            )?;
        }
        entries!(map, self.0, self.1.fields; returns);
        map.end()
    }
}

struct ParameterDocument<'a>(&'a Parameter, &'a ParameterFields);
impl Document<ParameterFields> for Parameter {
    type View<'a> = ParameterDocument<'a>;
    fn document<'a>(&'a self, presence: &'a ParameterFields) -> Self::View<'a> {
        ParameterDocument(self, presence)
    }
}
impl Serialize for ParameterDocument<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("name", &self.0.name)?;
        entries!(map, self.0, self.1; annotation, kind, default, default_known);
        map.end()
    }
}

struct RelationshipDocument<'a>(&'a Relationship, &'a RelationshipFields);
impl Document<RelationshipFields> for Relationship {
    type View<'a> = RelationshipDocument<'a>;
    fn document<'a>(&'a self, presence: &'a RelationshipFields) -> Self::View<'a> {
        RelationshipDocument(self, presence)
    }
}
impl Serialize for RelationshipDocument<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("id", &self.0.id)?;
        map.serialize_entry("kind", &self.0.kind)?;
        map.serialize_entry("source_id", &self.0.source_id)?;
        entries!(map, self.0, self.1; target_id, resolution, candidate_ids, expression, evidence_ids,
            provenance, record_ids, candidate_count, candidates_truncated, reason, through, decided_by);
        map.end()
    }
}

struct ScopeDocument<'a>(&'a TargetScope, &'a ScopeFields);
impl Document<ScopeFields> for TargetScope {
    type View<'a> = ScopeDocument<'a>;
    fn document<'a>(&'a self, presence: &'a ScopeFields) -> Self::View<'a> {
        ScopeDocument(self, presence)
    }
}
impl Serialize for ScopeDocument<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("scope_id", &self.0.scope_id)?;
        map.serialize_entry("mode", &self.0.mode)?;
        map.serialize_entry("rationale", &self.0.rationale)?;
        map.serialize_entry("provenance", &self.0.provenance)?;
        entries!(map, self.0, self.1; entity_kinds, relationship_kinds);
        map.end()
    }
}
