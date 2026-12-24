// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Serialize directory nodes whose nested field presence is retained.

use serde::ser::{Error, SerializeMap, SerializeSeq};
use serde::{Serialize, Serializer};

use crate::node::FieldPresence;
use crate::rule::Rule;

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

pub(crate) struct Declarations<'a>(
    pub(crate) &'a crate::model_declarations::Declarations,
    pub(crate) Option<&'a crate::node_uml::UmlPresence>,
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
            map.serialize_entry("trojan_horse", &reach.trojan_horse)?;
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

pub(crate) struct Rules<'a>(pub(crate) &'a [Rule]);

impl Serialize for Rules<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut sequence = serializer.serialize_seq(Some(self.0.len()))?;
        for rule in self.0 {
            sequence.serialize_element(&RuleDocument {
                kind: crate::rule::kind_of(rule),
                head: crate::rule::head_of(rule),
                fields: RuleFields(rule),
            })?;
        }
        sequence.end()
    }
}

#[derive(Serialize)]
struct RuleDocument<'a> {
    kind: crate::model::RuleKind,
    #[serde(flatten)]
    head: &'a crate::model::RuleHead,
    #[serde(flatten)]
    fields: RuleFields<'a>,
}

struct RuleFields<'a>(&'a Rule);

impl Serialize for RuleFields<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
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
            Rule::SignatureConformity(_) => {}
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
            Rule::Limit(rule) => limit(&mut map, rule)?,
            Rule::UnusedPublic(rule) => {
                map.serialize_entry("source", &rule.source)?;
                if !rule.item_kinds.is_empty() {
                    map.serialize_entry("item_kinds", &rule.item_kinds)?;
                }
                if rule.external_users_present {
                    map.serialize_entry("external_users", &rule.external_users)?;
                }
            }
            Rule::ExternalDependencyScope(rule) => external_dependency_scope(&mut map, rule)?,
            Rule::ForbiddenDependency(rule) => forbidden_dependency(&mut map, rule)?,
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

fn limit<M: SerializeMap>(map: &mut M, rule: &crate::limit::Limit) -> Result<(), M::Error> {
    map.serialize_entry("metric", &rule.metric)?;
    map.serialize_entry("unit", &rule.unit)?;
    map.serialize_entry("max", &rule.max)?;
    map.serialize_entry("source", &FileSource(&rule.source))?;
    if !rule.applications.is_empty() {
        map.serialize_entry("applications", &rule.applications)?;
    }
    Ok(())
}

fn external_dependency_scope<M: SerializeMap>(
    map: &mut M,
    rule: &crate::dependency::ExternalDependencyScope,
) -> Result<(), M::Error> {
    map.serialize_entry("dependency", &rule.dependency)?;
    if rule.sources_presence.allowed {
        map.serialize_entry("allowed_sources", &rule.allowed_sources)?;
    }
    if rule.sources_presence.exact {
        map.serialize_entry("exact_sources", &rule.exact_sources)?;
    }
    if let Some(ecosystem) = &rule.ecosystem {
        map.serialize_entry("ecosystem", ecosystem)?;
    }
    Ok(())
}

fn forbidden_dependency<M: SerializeMap>(
    map: &mut M,
    rule: &crate::dependency::ForbiddenDependency,
) -> Result<(), M::Error> {
    map.serialize_entry("source", &rule.source)?;
    map.serialize_entry("target", &rule.target)?;
    map.serialize_entry("include_type_checking", &rule.include_type_checking)?;
    let presence = &rule.presence;
    optional(
        map,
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
    Ok(())
}

struct FileSource<'a>(&'a crate::limit::FileSource);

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
