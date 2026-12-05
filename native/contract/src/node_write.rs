// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Serialize directory nodes whose nested field presence is retained.

use serde::ser::{Error, SerializeMap, SerializeSeq};
use serde::{Serialize, Serializer};

use crate::model::Requirement;
use crate::node::{FieldPresence, Node, RequirementPresence, NODE_SCHEMA};
use crate::ScanScope;

/// Serialize a node without rules or non-null declarations.
///
/// Rules and declarations are refused until their nested field presence is retained.
pub fn serialize_node(node: &Node) -> Result<Vec<u8>, serde_json::Error> {
    if !node.rules.is_empty() || node.declarations.is_some() {
        return Err(serde_json::Error::custom(
            "rule and declaration field presence is not retained",
        ));
    }
    let mut bytes = serde_json::to_vec_pretty(&Document(node))?;
    bytes.push(b'\n');
    Ok(bytes)
}

fn optional<M: SerializeMap, T: Serialize + ?Sized>(
    map: &mut M,
    name: &'static str,
    presence: FieldPresence,
    value: Option<&T>,
) -> Result<(), M::Error> {
    match presence {
        FieldPresence::Missing => Ok(()),
        FieldPresence::Null => map.serialize_entry(name, &Option::<()>::None),
        FieldPresence::Value => {
            let value = value.ok_or_else(|| M::Error::custom("missing parsed field value"))?;
            map.serialize_entry(name, value)
        }
    }
}

struct Document<'a>(&'a Node);

impl Serialize for Document<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let node = self.0;
        let component = &node.component;
        let presence = &node.presence;
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("schema", NODE_SCHEMA)?;
        map.serialize_entry("id", &component.id)?;
        map.serialize_entry("responsibilities", &component.responsibilities)?;
        map.serialize_entry(
            "forbidden_responsibilities",
            &component.forbidden_responsibilities,
        )?;
        optional(
            &mut map,
            "layer",
            *presence.layer(),
            component.layer.as_ref(),
        )?;
        optional(
            &mut map,
            "public",
            *presence.public(),
            component.public.as_ref(),
        )?;
        optional(
            &mut map,
            "planned",
            *presence.planned(),
            component.planned.as_ref(),
        )?;
        let requirements = component
            .requires
            .as_ref()
            .map(|items| Requirements(items, presence.requirements()));
        optional(
            &mut map,
            "requires",
            *presence.requires(),
            requirements.as_ref(),
        )?;
        let scan = component
            .scan
            .as_ref()
            .map(|scan| Scan(scan, *presence.scan_tsconfig()));
        optional(&mut map, "scan", *presence.scan(), scan.as_ref())?;
        optional(
            &mut map,
            "decided_by",
            *presence.decided_by(),
            component.decided_by.as_ref(),
        )?;
        optional(&mut map, "rules", *presence.rules(), Some(&node.rules))?;
        optional(
            &mut map,
            "declarations",
            *presence.declarations(),
            node.declarations.as_ref(),
        )?;
        map.end()
    }
}

struct Requirements<'a>(&'a [Requirement], &'a [RequirementPresence]);

impl Serialize for Requirements<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0.len() != self.1.len() {
            return Err(S::Error::custom(
                "requirement presence does not match values",
            ));
        }
        let mut sequence = serializer.serialize_seq(Some(self.0.len()))?;
        for (requirement, presence) in self.0.iter().zip(self.1) {
            sequence.serialize_element(&RequirementDocument(requirement, presence))?;
        }
        sequence.end()
    }
}

struct RequirementDocument<'a>(&'a Requirement, &'a RequirementPresence);

impl Serialize for RequirementDocument<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("component", &self.0.component)?;
        map.serialize_entry("rationale", &self.0.rationale)?;
        optional(
            &mut map,
            "through",
            *self.1.through(),
            Some(&self.0.through),
        )?;
        optional(
            &mut map,
            "decided_by",
            *self.1.decided_by(),
            self.0.decided_by.as_ref(),
        )?;
        map.end()
    }
}

struct Scan<'a>(&'a ScanScope, FieldPresence);

impl Serialize for Scan<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("language", self.0.language())?;
        map.serialize_entry("roots", self.0.roots())?;
        map.serialize_entry("namespace", self.0.namespace())?;
        optional(&mut map, "tsconfig", self.1, self.0.tsconfig().as_ref())?;
        map.end()
    }
}
