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

/// Serialize a node while retaining the presence of its source fields.
pub fn serialize_node(node: &Node) -> Result<Vec<u8>, serde_json::Error> {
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
            node.declarations
                .as_ref()
                .map(|value| Declarations(value, node.uml_presence.as_ref()))
                .as_ref(),
        )?;
        map.end()
    }
}

struct Declarations<'a>(
    &'a crate::model_declarations::Declarations,
    Option<&'a crate::node_uml::UmlPresence>,
);

impl Serialize for Declarations<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let value = self.0;
        let presence = &value.presence;
        let mut map = serializer.serialize_map(None)?;
        if presence.public_api {
            map.serialize_entry("public_api", &value.public_api)?;
        }
        if presence.public_api_provenance {
            map.serialize_entry("public_api_provenance", &value.public_api_provenance)?;
        }
        if presence.compat {
            map.serialize_entry("compat", &value.compat)?;
        }
        if presence.measurement_budgets {
            map.serialize_entry("measurement_budgets", &value.measurement_budgets)?;
        }
        if let Some(budgets) = &value.facade_budgets {
            map.serialize_entry("facade_budgets", budgets)?;
        }
        if let Some(budgets) = &value.coupling_budgets {
            map.serialize_entry("coupling_budgets", budgets)?;
        }
        match (&value.uml, self.1) {
            (Some(target), Some(presence)) => {
                map.serialize_entry("uml", &crate::node_uml::UmlDocument(target, presence))?
            }
            (None, None) => {}
            _ => return Err(S::Error::custom("UML presence does not match value")),
        }
        if presence.premises {
            map.serialize_entry("premises", &value.premises)?;
        }
        if presence.window_patterns {
            map.serialize_entry("window_patterns", &value.window_patterns)?;
        }
        if presence.trojan_horse_reach {
            map.serialize_entry("trojan_horse_reach", &ReachList(&value.trojan_horse_reach))?;
        }
        if presence.door_reach {
            map.serialize_entry("door_reach", &ReachList(&value.trojan_horse_reach))?;
        }
        map.end()
    }
}

struct ReachList<'a>(&'a [crate::trojan_horse_reach::TrojanHorseReach]);

impl Serialize for ReachList<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut sequence = serializer.serialize_seq(Some(self.0.len()))?;
        for reach in self.0 {
            sequence.serialize_element(&Reach(reach))?;
        }
        sequence.end()
    }
}

struct Reach<'a>(&'a crate::trojan_horse_reach::TrojanHorseReach);

impl Serialize for Reach<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let reach = self.0;
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("id", &reach.id)?;
        map.serialize_entry("module", &reach.module)?;
        if !reach.trojan_horse.is_empty() {
            let key = if reach.presence.door {
                "door"
            } else {
                "trojan_horse"
            };
            map.serialize_entry(key, &reach.trojan_horse)?;
        }
        if let Some(value) = &reach.site_name {
            map.serialize_entry("name", value)?;
        }
        if let Some(value) = &reach.site_count {
            map.serialize_entry("count", value)?;
        }
        if let Some(value) = &reach.line {
            map.serialize_entry("line", value)?;
        }
        if let Some(value) = &reach.scope {
            map.serialize_entry("scope", value)?;
        }
        if let Some(value) = &reach.statement {
            map.serialize_entry("statement", value)?;
        }
        if let Some(value) = &reach.loads {
            map.serialize_entry("loads", value)?;
        }
        if reach.presence.changes {
            map.serialize_entry("changes", &reach.changes)?;
        }
        if reach.presence.covers {
            map.serialize_entry("covers", &reach.covers)?;
        }
        if reach.presence.user_code {
            map.serialize_entry("user_code", &reach.user_code)?;
        }
        map.serialize_entry("rationale", &reach.rationale)?;
        map.serialize_entry("provenance", &reach.provenance)?;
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
            Rule::FileSize(rule) => {
                map.serialize_entry("source", &FileSource(&rule.source))?;
                map.serialize_entry("max_lines", &rule.max_lines)?;
            }
            Rule::UnusedPublic(rule) => {
                map.serialize_entry("source", &rule.source)?;
                if !rule.item_kinds.is_empty() {
                    map.serialize_entry("item_kinds", &rule.item_kinds)?;
                }
                if rule.external_users_present {
                    map.serialize_entry("external_users", &rule.external_users)?;
                }
            }
            Rule::ExternalDependencyScope(rule) => {
                map.serialize_entry("dependency", &rule.dependency)?;
                if rule.sources_presence.allowed {
                    map.serialize_entry("allowed_sources", &rule.allowed_sources)?;
                }
                if rule.sources_presence.exact {
                    map.serialize_entry("exact_sources", &rule.exact_sources)?;
                }
            }
            Rule::ForbiddenDependency(rule) => {
                map.serialize_entry("source", &rule.source)?;
                map.serialize_entry("target", &rule.target)?;
                map.serialize_entry("include_type_checking", &rule.include_type_checking)?;
                let presence = &rule.presence;
                optional(
                    &mut map,
                    "target_symbol",
                    presence.target_symbol,
                    rule.target_symbol.as_ref(),
                )?;
                if presence.source_symbol_only {
                    map.serialize_entry("source_symbol_only", &rule.source_symbol_only)?;
                }
                if presence.allowed_sources {
                    map.serialize_entry("allowed_sources", &rule.allowed_sources)?;
                }
                if presence.source_match {
                    map.serialize_entry("source_match", &rule.source_match)?;
                }
                if presence.target_match {
                    map.serialize_entry("target_match", &rule.target_match)?;
                }
                if presence.target_kind {
                    map.serialize_entry("target_kind", &rule.target_kind)?;
                }
                if presence.indirect {
                    map.serialize_entry("indirect", &rule.indirect)?;
                }
            }
            Rule::ForbiddenConstruct(rule) => {
                map.serialize_entry("source", &rule.source)?;
                map.serialize_entry("constructs", &rule.constructs)?;
                if rule.sources_presence.allowed {
                    map.serialize_entry("allowed_sources", &rule.allowed_sources)?;
                }
                if rule.sources_presence.exact {
                    map.serialize_entry("exact_sources", &rule.exact_sources)?;
                }
                if rule.type_ignores_present {
                    map.serialize_entry("allowed_type_ignores", &rule.allowed_type_ignores)?;
                }
                if let Some(selector) = &rule.selector {
                    map.serialize_entry("selector", &ConstructSelector(selector))?;
                }
            }
        }
        map.end()
    }
}

struct FileSource<'a>(&'a crate::file_size::FileSource);

impl Serialize for FileSource<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("include", &self.0.include)?;
        if self.0.exclude_present {
            map.serialize_entry("exclude", &self.0.exclude)?;
        }
        map.end()
    }
}

struct ConstructSelector<'a>(&'a crate::model_constructs::ConstructSelector);

impl Serialize for ConstructSelector<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("receiver", &self.0.receiver)?;
        map.serialize_entry("role", &self.0.role)?;
        optional(
            &mut map,
            "member",
            self.0.member_presence,
            self.0.member.as_ref(),
        )?;
        optional(
            &mut map,
            "literal",
            self.0.literal_presence,
            self.0.literal.as_ref(),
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
