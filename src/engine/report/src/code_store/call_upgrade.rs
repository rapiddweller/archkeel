// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Project one accepted call site. Only a declaration can be a path endpoint.

use std::borrow::Cow;
use std::collections::BTreeMap;

use archkeel_facts::ids::FactId;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::Status;
use archkeel_store::RelationResolution;

use super::navigation::UpgradedCallLink;
use crate::base_store::call_rows::{CallBinding, CallView};
use crate::base_store::location_index::record_key;
use crate::base_store::metrics::{resolve_observed_module, BuiltGraphContext, SourceFile};
use crate::explorer::Call;
use crate::location::Location;

pub(super) struct NavigationContext<'a> {
    pub scope: Option<&'a str>,
    pub base_target: Option<&'a str>,
    pub links: &'a BTreeMap<String, UpgradedCallLink>,
    pub graph: &'a BuiltGraphContext,
    pub locations: &'a BTreeMap<String, Location>,
    pub typescript: bool,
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
    let link = context.links.get(call.id.as_str()).filter(|candidate| {
        call.target_definition_id.is_none()
            && candidate
                .evidence_ids
                .first()
                .is_some_and(|first| call.evidence_ids.iter().any(|id| id.as_str() == first))
    });
    let target = call
        .target_definition_id
        .as_ref()
        .or_else(|| link.map(|item| &item.target_definition_id))
        .map(|id| context.definition(id))
        .transpose()?
        .flatten();
    let mut resolution = if target.is_some()
        && (link.is_some() || (context.typescript && call.status == Status::PartiallyResolved))
    {
        RelationResolution::SourceCandidate
    } else if target.is_none() && call.status == Status::Resolved {
        RelationResolution::Unresolved
    } else {
        RelationResolution::try_from(Status::as_str(call.status))
            .map_err(|_| ProjectionError::InvalidStatus)?
    };
    let target = match target {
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
            NavigationTarget::Unknown | NavigationTarget::ConflictingProfiles => None,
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
        resolve_observed_module(
            &self.call.source_module,
            context.scope,
            SourceFile::of(Some(&self.call.source_file)),
            &context.graph.module_fact_ids,
        )
        .map_err(ProjectionError::InvalidIdentity)
    }

    /// A navigation link replaces the written evidence of the site.
    fn evidence_ids(&self) -> Vec<&str> {
        self.link.map_or_else(
            || {
                self.call
                    .evidence_ids
                    .iter()
                    .map(|id| id.as_str())
                    .collect()
            },
            |link| link.evidence_ids.iter().map(String::as_str).collect(),
        )
    }

    /// The file that counts this site, also when the row already exists in Base.
    pub(super) fn first_evidence_path<'b>(
        &self,
        context: &NavigationContext<'b>,
    ) -> Option<&'b str> {
        self.evidence_ids()
            .into_iter()
            .find_map(|id| context.locations.get(id))
            .map(|place| place.path.as_str())
    }

    pub(super) fn view(
        &self,
        context: &NavigationContext<'_>,
    ) -> Result<CallView<'_>, ProjectionError> {
        let call = self.call;
        let target_definition_id = self.project_target().and_then(|_| {
            self.link
                .map(|l| &l.target_definition_id)
                .or(call.target_definition_id.as_ref())
        });
        let mut reason = call.reason.as_deref().map(Cow::Borrowed);
        let mut binding = None;
        if matches!(self.target, NavigationTarget::ConflictingProfiles) {
            let conflict = "Base and Code identify different declarations for this call.";
            reason = Some(match call.reason.as_deref() {
                Some(original) if !original.is_empty() => {
                    Cow::Owned(format!("{conflict} {original}"))
                }
                _ => Cow::Borrowed(conflict),
            });
        } else if let Some(link) = self.link {
            binding = Some(CallBinding::Linked(&link.binding));
        } else if self.resolution == RelationResolution::SourceCandidate {
            binding = Some(CallBinding::Signature {
                kind: "compiler_signature",
            });
            if call.reason.as_deref().is_none_or(str::is_empty) {
                reason = Some(Cow::Borrowed(
                    "The compiler signature does not prove a runtime callee.",
                ));
            }
        }
        Ok(CallView {
            source: self.relation_source(context)?,
            target: self.project_target().map(str::to_owned),
            resolution: self.resolution,
            status: self.resolution.as_str(),
            target_definition_id,
            evidence_ids: self.evidence_ids(),
            reason,
            binding,
            written: false,
        })
    }
}
