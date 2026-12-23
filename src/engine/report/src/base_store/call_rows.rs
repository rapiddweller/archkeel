// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The one builder of a call relation, for Base and Code stores.

use std::borrow::Cow;
use std::collections::BTreeMap;

use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};
use archkeel_facts::nested::{CallOperation, NavigationBinding};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::Status;
use archkeel_store::{RelationKind, RelationResolution};
use serde::Serialize;

use super::location_index::{compact_json, record_key};
use super::metrics::{resolve_observed_module, BuiltGraphContext, SourceFile};
use super::origin_sites::evidence_sites;
use super::relation_body::{can_reconstruct_source_file, RelationParts, SectionKind};
use super::relation_rows::relation_key;
use crate::explorer::{Call, FileReference, RelationProvenance};
use crate::location::Location;

/// What a store layer decides about one written call.
pub(crate) struct CallView<'a> {
    pub(crate) source: Option<String>,
    pub(crate) target: Option<String>,
    pub(crate) resolution: RelationResolution,
    pub(crate) status: &'static str,
    pub(crate) target_definition_id: Option<&'a FactId>,
    pub(crate) evidence_ids: Vec<&'a str>,
    pub(crate) reason: Option<Cow<'a, str>>,
    pub(crate) binding: Option<CallBinding<'a>>,
    /// The record fields that only the Base row keeps.
    pub(crate) written: bool,
}

#[derive(Serialize)]
#[serde(untagged)]
pub(crate) enum CallBinding<'a> {
    Linked(&'a NavigationBinding),
    Signature { kind: &'static str },
}

#[derive(Serialize)]
struct CallBody<'a> {
    #[serde(flatten)]
    written: Option<Written<'a>>,
    source_module: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_file: Option<&'a FileReference>,
    #[serde(skip_serializing_if = "Option::is_none")]
    target_definition_id: Option<&'a FactId>,
    expression: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<Cow<'a, str>>,
    status: &'static str,
    targets: &'a [String],
    candidates: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    binding: Option<CallBinding<'a>>,
}

#[derive(Serialize)]
struct Written<'a> {
    provenance: &'a RelationProvenance,
    evidence_class: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    written_operation: Option<CallOperation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expression_evidence_id: Option<&'a EvidenceId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    written_source_root: Option<&'a ModuleName>,
    #[serde(skip_serializing_if = "Option::is_none")]
    binding_import_id: Option<&'a Nullable<FactId>>,
    candidates_truncated: bool,
    candidate_count: i64,
}

pub(crate) fn call_parts(
    call: &Call,
    view: CallView<'_>,
    scope: Option<&str>,
    ctx: &BuiltGraphContext,
    locations: &BTreeMap<String, Location>,
) -> Result<RelationParts, String> {
    let key = relation_key(SectionKind::Call, call.id.as_str().to_owned(), scope)?;
    let sites = evidence_sites(
        view.evidence_ids.into_iter().map(|id| (id, None)),
        scope,
        locations,
    );
    let observed_file = match &call.source_file {
        FileReference::Observed { id } => Some(id.as_str()),
        FileReference::NotObserved | FileReference::Ambiguous => None,
    };
    let stored_in_element = can_reconstruct_source_file(
        RelationKind::Call,
        scope,
        Some(&call.source_module),
        observed_file,
        sites.first().map(|site| site.path.as_str()),
        ctx,
    );
    let body = compact_json(&CallBody {
        written: view.written.then(|| Written {
            provenance: &call.provenance,
            evidence_class: call.evidence_class,
            written_operation: call.written_operation,
            expression_evidence_id: call.expression_evidence_id.as_ref(),
            written_source_root: call.written_source_root.as_ref(),
            binding_import_id: (!call.binding_import_id.is_absent())
                .then_some(&call.binding_import_id),
            candidates_truncated: call.candidates_truncated,
            candidate_count: call.candidate_count,
        }),
        source_module: &call.source_module,
        source_file: (!stored_in_element).then_some(&call.source_file),
        target_definition_id: view.target_definition_id,
        expression: &call.expression,
        reason: view.reason,
        status: view.status,
        targets: &call.targets,
        candidates: &call.targets,
        binding: view.binding,
    })?;
    Ok(RelationParts {
        key,
        base_kind: RelationKind::Call,
        kind: RelationKind::Call,
        has_domain: false,
        raw_source: view.source.clone(),
        raw_target: view.target.clone(),
        source: view.source,
        target: view.target,
        part: scope.map(str::to_owned),
        resolution: Some(view.resolution),
        fact_id: Some(call.id.as_str().to_owned()),
        edge_id: None,
        count: Some(1),
        sites,
        incomplete: false,
        body,
    })
}

/// The Base row states what the producer wrote; only an unbound `resolved` call is downgraded.
pub(crate) fn written_view<'a>(
    call: &'a Call,
    scope: Option<&str>,
    ctx: &BuiltGraphContext,
) -> Result<CallView<'a>, String> {
    let definition = |id: &FactId| {
        Some(id.as_str())
            .filter(|id| !id.is_empty())
            .map(|id| record_key("definition", id, scope))
            .transpose()
    };
    let caller = match &call.source_definition_id {
        Nullable::Value(id) => definition(id)?,
        Nullable::Null | Nullable::Absent => None,
    };
    let source = match caller {
        Some(key) => Some(key),
        None => resolve_observed_module(
            &call.source_module,
            scope,
            SourceFile::of(Some(&call.source_file)),
            &ctx.module_fact_ids,
        )?,
    };
    let target = match &call.target_definition_id {
        Some(id) => definition(id)?,
        None => None,
    };
    let status = Status::as_str(call.status);
    let resolution = if target.is_none() && call.status == Status::Resolved {
        RelationResolution::Unresolved
    } else {
        RelationResolution::try_from(status).map_err(|error| error.to_string())?
    };
    Ok(CallView {
        source,
        target,
        resolution,
        status,
        target_definition_id: call.target_definition_id.as_ref(),
        evidence_ids: call.evidence_ids.iter().map(|id| id.as_str()).collect(),
        reason: call.reason.as_deref().map(Cow::Borrowed),
        binding: None,
        written: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    #[test]
    fn call_name_resolution_does_not_bind_a_target_endpoint() {
        let id = |text: &str| serde_json::from_value::<FactId>(json!(text)).expect("id");
        let call = |target_definition_id| Call {
            id: id("SITE-probe"),
            provenance: RelationProvenance::Observed,
            evidence_class: "fact",
            source_module: "httpx._client".to_owned(),
            source_file: FileReference::NotObserved,
            source_definition_id: Nullable::Value(id("SYM-caller")),
            target_definition_id,
            written_operation: None,
            expression_evidence_id: None,
            written_source_root: None,
            binding_import_id: Nullable::Null,
            expression: "_port_or_default".to_owned(),
            targets: vec!["httpx._client._port_or_default".to_owned()],
            status: Status::Resolved,
            reason: None,
            candidates_truncated: false,
            candidate_count: 1,
            evidence_ids: vec![serde_json::from_value(json!("EVD-call")).expect("evidence")],
        };
        let locations = BTreeMap::from([(
            "EVD-call".to_owned(),
            Location {
                path: "httpx/_client.py".to_owned(),
                line: 90,
                ..Location::default()
            },
        )]);
        let ctx = BuiltGraphContext {
            elements: Vec::new(),
            elem_meta: BTreeMap::new(),
            elem_index_by_id_path: BTreeMap::new(),
            module_fact_ids: BTreeMap::new(),
        };
        for (target, expected, resolution) in [
            (None, None, RelationResolution::Unresolved),
            (
                Some(id("SYM-port")),
                Some("definition:SYM-port"),
                RelationResolution::Resolved,
            ),
        ] {
            let record = call(target);
            let view = written_view(&record, None, &ctx).expect("view");
            let parts = call_parts(&record, view, None, &ctx, &locations).expect("parts");
            assert_eq!(parts.target.as_deref(), expected);
            assert_eq!(parts.resolution, Some(resolution));
            assert_eq!(parts.sites.len(), 1);
            let body: Value = serde_json::from_str(&parts.body).expect("body");
            assert_eq!(body["status"], "resolved");
            assert_eq!(body["candidates"], body["targets"]);
            assert_eq!(body["binding_import_id"], Value::Null);
            assert!(body
                .as_object()
                .expect("body")
                .contains_key("binding_import_id"));
        }
    }
}
