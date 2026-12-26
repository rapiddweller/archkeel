// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Project one accepted call site. Only a declaration can be a path endpoint.

use std::collections::BTreeMap;

use archkeel_facts::ids::FactId;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::Status;
use archkeel_store::RelationResolution;
use serde_json::{json, Map, Value};

use super::navigation::UpgradedCallLink;
use crate::base_store::location_index::{record_key, EvidenceLocations};
use crate::base_store::metrics::{resolve_module_endpoint, BuiltGraphContext};
use crate::explorer::Call;

pub(super) struct NavigationContext<'a> {
    pub scope: Option<&'a str>,
    pub base_target: Option<&'a str>,
    pub links: &'a BTreeMap<String, UpgradedCallLink>,
    pub graph: &'a BuiltGraphContext,
    pub locations: &'a EvidenceLocations<'a>,
    pub signature_call_candidates: bool,
}

#[derive(Debug)]
pub(super) enum ProjectionError {
    InvalidIdentity(String),
    InvalidStatus,
}

impl std::fmt::Display for ProjectionError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidIdentity(reason) => write!(out, "invalid call identity: {reason}"),
            Self::InvalidStatus => out.write_str("unsupported call status"),
        }
    }
}

pub(super) struct ProjectedCall<'a> {
    call: &'a Call,
    link: Option<&'a UpgradedCallLink>,
    pub source: Option<String>,
    target: NavigationTarget,
    pub resolution: RelationResolution,
}

enum NavigationTarget {
    Project(String),
    Unknown,
    ConflictingProfiles,
    ConflictingEvidence,
}

impl NavigationContext<'_> {
    fn definition(&self, id: &FactId) -> Result<Option<String>, ProjectionError> {
        let key = record_key("definition", id.as_str(), self.scope)
            .map_err(ProjectionError::InvalidIdentity)?;
        Ok(self.graph.elem_meta.contains_key(&key).then_some(key))
    }
}

pub(super) fn project_code_call<'a>(
    call: &'a Call,
    context: &NavigationContext<'a>,
) -> Result<ProjectedCall<'a>, ProjectionError> {
    let source = match &call.source_definition_id {
        Nullable::Value(id) => context.definition(id)?,
        Nullable::Null | Nullable::Absent => None,
    };
    let candidate = context.links.get(call.id.as_str()).filter(|candidate| {
        candidate
            .evidence_ids
            .first()
            .is_some_and(|first| call.evidence_ids.iter().any(|id| id.as_str() == first))
    });
    let contradicted = call
        .target_definition_id
        .as_ref()
        .zip(candidate)
        .is_some_and(|(own, candidate)| *own != candidate.target_definition_id);
    let link = candidate.filter(|_| call.target_definition_id.is_none());
    let target = call
        .target_definition_id
        .as_ref()
        .or_else(|| link.map(|item| &item.target_definition_id))
        .map(|id| context.definition(id))
        .transpose()?
        .flatten();
    let mut resolution = if target.is_some()
        && (link.is_some()
            || (context.signature_call_candidates && call.status == Status::PartiallyResolved))
    {
        RelationResolution::SourceCandidate
    } else if target.is_none() && call.status == Status::Resolved {
        RelationResolution::Unresolved
    } else {
        RelationResolution::try_from(Status::as_str(call.status))
            .map_err(|_| ProjectionError::InvalidStatus)?
    };
    let target = match target {
        _ if contradicted => {
            resolution = RelationResolution::Unknown;
            NavigationTarget::ConflictingEvidence
        }
        Some(key) if context.base_target.is_some_and(|base| base != key) => {
            resolution = RelationResolution::Unknown;
            NavigationTarget::ConflictingProfiles
        }
        Some(key) => NavigationTarget::Project(key),
        None => NavigationTarget::Unknown,
    };
    Ok(ProjectedCall {
        call,
        link: link.filter(|_| matches!(target, NavigationTarget::Project(_))),
        source,
        target,
        resolution,
    })
}

impl ProjectedCall<'_> {
    pub(super) fn project_target(&self) -> Option<&str> {
        match &self.target {
            NavigationTarget::Project(key) => Some(key),
            NavigationTarget::Unknown
            | NavigationTarget::ConflictingProfiles
            | NavigationTarget::ConflictingEvidence => None,
        }
    }

    /// The relation keeps a module as context when the site has no caller declaration.
    pub(super) fn relation_source(
        &self,
        context: &NavigationContext<'_>,
    ) -> Result<Option<String>, ProjectionError> {
        if self.source.is_some() {
            return Ok(self.source.clone());
        }
        resolve_module_endpoint(
            &self.call.source_module,
            context.scope,
            Some(&json!(self.call.source_file)),
            &context.graph.module_fact_ids,
        )
        .map_err(ProjectionError::InvalidIdentity)
    }

    // Only the existing relation writer needs the serialized body.
    pub(super) fn relation_body(&self, context: &NavigationContext<'_>) -> Map<String, Value> {
        let call = self.call;
        let mut row = Map::new();
        let ids = self.link.map_or_else(
            || {
                call.evidence_ids
                    .iter()
                    .map(|id| id.as_str())
                    .collect::<Vec<_>>()
            },
            |link| link.evidence_ids.iter().map(String::as_str).collect(),
        );
        let evidence: Vec<_> = ids
            .iter()
            .filter_map(|id| context.locations.object(id).map(Value::Object))
            .collect();
        let status = match self.resolution {
            RelationResolution::SourceCandidate => "source_candidate",
            RelationResolution::Unresolved => "unresolved",
            RelationResolution::Unknown => "unknown",
            _ => Status::as_str(call.status),
        };
        let target = self.project_target().and_then(|_| {
            self.link
                .map(|l| &l.target_definition_id)
                .or(call.target_definition_id.as_ref())
        });
        row.insert("id".into(), json!(call.id));
        row.insert("fact_id".into(), json!(call.id));
        row.insert("part".into(), json!(context.scope));
        row.insert("source_module".into(), json!(call.source_module));
        row.insert("source_file".into(), json!(call.source_file));
        row.insert("target_definition_id".into(), json!(target));
        row.insert("expression".into(), json!(call.expression));
        row.insert("reason".into(), json!(call.reason));
        row.insert("status".into(), json!(status));
        row.insert("resolution".into(), json!(status));
        row.insert("evidence_ids".into(), json!(ids));
        row.insert("evidence".into(), Value::Array(evidence));
        row.insert("targets".into(), json!(call.targets));
        row.insert("candidates".into(), json!(call.targets));
        let conflict = match self.target {
            NavigationTarget::ConflictingProfiles => {
                Some("Base and Code identify different declarations for this call.")
            }
            NavigationTarget::ConflictingEvidence => {
                Some("The call and its navigation link identify different declarations.")
            }
            NavigationTarget::Project(_) | NavigationTarget::Unknown => None,
        };
        if let Some(conflict) = conflict {
            let reason = match call.reason.as_deref() {
                Some(original) if !original.is_empty() => format!("{conflict} {original}"),
                _ => conflict.to_owned(),
            };
            row.insert("reason".into(), json!(reason));
        } else if let Some(link) = self.link {
            row.insert("binding".into(), json!(link.binding));
        } else if self.resolution == RelationResolution::SourceCandidate {
            row.insert("binding".into(), json!({"kind": "compiler_signature"}));
            if call.reason.as_deref().is_none_or(str::is_empty) {
                row.insert(
                    "reason".into(),
                    json!("The compiler signature does not prove a runtime callee."),
                );
            }
        }
        row
    }
}

pub(super) fn fact_locations(
    row: &Map<String, Value>,
    locations: &EvidenceLocations<'_>,
) -> Vec<Value> {
    row.get("evidence_ids")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|id| locations.object(id).map(Value::Object))
        .collect()
}
