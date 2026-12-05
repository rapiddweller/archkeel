// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Serialize directory nodes whose nested field presence is retained.

use serde::ser::{Error, SerializeMap, SerializeSeq};
use serde::{Serialize, Serializer};

use crate::model::Requirement;
use crate::node::{FieldPresence, Node, RequirementPresence, NODE_SCHEMA};
use crate::Rule;
use crate::ScanScope;

/// Serialize a node with supported structure rules and without non-null declarations.
///
/// Other rules and non-null declarations are refused until their field presence is retained.
pub fn serialize_node(node: &Node) -> Result<Vec<u8>, serde_json::Error> {
    if node.rules.iter().any(|rule| {
        !matches!(
            rule,
            Rule::InterfaceBoundary(_)
                | Rule::NoComponentCycles(_)
                | Rule::CompleteRequires(_)
                | Rule::SiblingIsolation(_)
                | Rule::CompleteAssignment(_)
                | Rule::CompleteExternalScope(_)
                | Rule::RootLayout(_)
                | Rule::LayerOrder(_)
        )
    }) || node.declarations.is_some()
    {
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
        optional(
            &mut map,
            "rules",
            *presence.rules(),
            Some(&Rules(&node.rules)),
        )?;
        optional(
            &mut map,
            "declarations",
            *presence.declarations(),
            node.declarations.as_ref(),
        )?;
        map.end()
    }
}

struct Rules<'a>(&'a [Rule]);

impl Serialize for Rules<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut sequence = serializer.serialize_seq(Some(self.0.len()))?;
        for rule in self.0 {
            sequence.serialize_element(&RuleDocument(rule))?;
        }
        sequence.end()
    }
}

struct RuleDocument<'a>(&'a Rule);

impl Serialize for RuleDocument<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        let head = crate::head_of(self.0);
        map.serialize_entry("kind", &crate::kind_of(self.0))?;
        map.serialize_entry("id", &head.id)?;
        map.serialize_entry("rationale", &head.rationale)?;
        map.serialize_entry("provenance", &head.provenance)?;
        map.serialize_entry("decided_by", &head.decided_by)?;
        match self.0 {
            Rule::InterfaceBoundary(rule) => {
                if rule.include_type_checking_present {
                    map.serialize_entry("include_type_checking", &rule.include_type_checking)?;
                }
                if let Some(grants) = &rule.module_object_grants {
                    map.serialize_entry("module_object_grants", grants)?;
                }
            }
            Rule::NoComponentCycles(rule) => {
                optional(&mut map, "level", rule.level_presence, Some(&rule.level))?;
                optional(
                    &mut map,
                    "components",
                    rule.components_presence,
                    rule.components.as_ref(),
                )?;
            }
            Rule::CompleteRequires(rule) => {
                if rule.include_type_checking_present {
                    map.serialize_entry("include_type_checking", &rule.include_type_checking)?;
                }
            }
            Rule::SiblingIsolation(rule) => {
                map.serialize_entry("members", &rule.members)?;
                if rule.include_type_checking_present {
                    map.serialize_entry("include_type_checking", &rule.include_type_checking)?;
                }
            }
            Rule::CompleteAssignment(rule) | Rule::CompleteExternalScope(rule) => {
                map.serialize_entry("source", &rule.source)?;
            }
            Rule::RootLayout(rule) => {
                map.serialize_entry("root", &rule.root)?;
                map.serialize_entry("allowed_children", &rule.allowed_children)?;
            }
            Rule::LayerOrder(rule) => {
                map.serialize_entry("layers", &rule.layers)?;
                if let Some(components) = &rule.components {
                    map.serialize_entry("components", components)?;
                }
            }
            _ => return Err(S::Error::custom("rule field presence is not retained")),
        }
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
