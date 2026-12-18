// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Code-layer persistent SQLite publication via `archkeel-core scan --store`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use archkeel_facts::envelope::Facts;
use archkeel_report::{
    collect_definition_body_spans, explorer_parts, prepare_code_store, CodePartInput,
    CodeProjectGap, CodeStoreContext, ExplorerPart,
};
use archkeel_runner::{
    definition_body_digests, DefinitionBodySpan, Identity, LanguagePrepared, PhaseClock,
    PrepareError, Scanned,
};
use archkeel_store::{
    probe_store, read_base_delta_refs, write_code_store, ArtifactKind, BaseDeltaRefs, BaseTables,
    CodeStoreInput, LayerKind, ProbeOutcome, SnapshotMeta, StoreError, StoreIdentityCheck,
    StorePlan,
};
use serde::Serialize;

use crate::scan::{ScanRequest, MAX_BYTES};
use crate::store_identity::{compute_with_inventory, ComputedIdentity};
use crate::store_publish_context::{identity_request, make_code_plan, INPUTS_CHANGED};

/// Code-layer receipt attached to `StorePublishReceipt` when `code_index` is enabled.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct CodeStorePublishReceipt {
    pub(crate) status: &'static str,
    pub(crate) store_path: String,
    pub(crate) evidence_key: String,
    pub(crate) code_key: String,
    pub(crate) bytes: u64,
    pub(crate) reclaimed_bytes: u64,
    pub(crate) user_version: u32,
}

type CollectedCodeScans = (Vec<(String, Scanned)>, bool, Vec<CodeProjectGap>);
type ProjectedCodePart<'a> = (Option<String>, &'a Facts, ExplorerPart);

/// Probe or build and atomically publish `<evidence_key>--code-<code_key>.sqlite3`.
pub(crate) fn publish_code_layer(
    request: &ScanRequest,
    artifact_kind: ArtifactKind,
    abs_cache: &Path,
    pre: &ComputedIdentity,
    base_plan: &StorePlan,
    built_base: Option<&BaseTables>,
    clock: &PhaseClock,
) -> Result<CodeStorePublishReceipt, (u8, String)> {
    let (plan, final_path) = make_code_plan(
        abs_cache,
        &pre.response.repo_hash,
        &pre.response.evidence_key,
        &pre.response.code_key,
    );
    if let Some(hit) = probe_existing_code(&plan, &final_path, pre)? {
        return Ok(hit);
    }

    let scan_id = Identity {
        root: &request.root,
        config: request.config_path(),
        discover_root: request.discover_root,
        git_head: Some(&pre.response.git_head),
        dirty: Some(pre.response.dirty),
    };
    let (scans, scoped, project_gaps) =
        collect_code_scans(request, artifact_kind, &scan_id, clock)?;
    let projected = project_explorer_parts(&scans, scoped)?;
    let part_inputs: Vec<CodePartInput<'_>> = projected
        .iter()
        .map(|(part_id, facts, explorer)| CodePartInput {
            part_id: part_id.as_deref(),
            explorer,
            facts: Some(*facts),
            project_gap: None,
        })
        .collect();
    let body_digests = compute_body_digests(request, &part_inputs, &pre.inventory.entries)?;
    let base_delta = match built_base {
        Some(tables) => delta_refs_from_base_tables(tables),
        None => read_base_delta_refs(base_plan).map_err(|e| (2, e.to_string()))?,
    };
    let ctx = CodeStoreContext {
        file_digests: &pre.inventory.entries,
        body_digests: &body_digests,
        base_delta: &base_delta,
        project_gaps: &project_gaps,
    };
    let code_tables = prepare_code_store(&part_inputs, &ctx).map_err(|e| (2, e))?;
    let limitations_recorded = !scans.is_empty()
        && project_gaps.is_empty()
        && scans
            .iter()
            .all(|(_, s)| s.reply.facts().limitations.is_some());

    write_code_artifact(
        request,
        artifact_kind,
        pre,
        &plan,
        &code_tables,
        limitations_recorded,
    )
}

fn probe_existing_code(
    plan: &StorePlan,
    final_path: &Path,
    pre: &ComputedIdentity,
) -> Result<Option<CodeStorePublishReceipt>, (u8, String)> {
    let check = StoreIdentityCheck {
        canonical_root: &pre.response.canonical_root,
        layer: LayerKind::Code,
        evidence_key: &pre.response.evidence_key,
        secondary_key: &pre.response.code_key,
        eval_build: None,
    };
    match probe_store(plan, &check).map_err(|e| (2, e.to_string()))? {
        ProbeOutcome::Hit { user_version, .. } => {
            let bytes = fs::metadata(final_path).map(|m| m.len()).unwrap_or(0);
            Ok(Some(CodeStorePublishReceipt {
                status: "hit",
                store_path: final_path.display().to_string(),
                evidence_key: pre.response.evidence_key.clone(),
                code_key: pre.response.code_key.clone(),
                bytes,
                reclaimed_bytes: 0,
                user_version,
            }))
        }
        ProbeOutcome::Missing | ProbeOutcome::Incompatible { .. } => Ok(None),
    }
}

fn compute_body_digests(
    request: &ScanRequest,
    part_inputs: &[CodePartInput<'_>],
    file_digests: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, (u8, String)> {
    let spans = collect_definition_body_spans(part_inputs, file_digests).map_err(|e| (2, e))?;
    let runner_spans: Vec<DefinitionBodySpan> = spans
        .into_iter()
        .map(|s| DefinitionBodySpan {
            id: s.id,
            path: s.path,
            start_line: s.start_line,
            end_line: s.end_line,
        })
        .collect();
    definition_body_digests(
        &request.root,
        request.discover_root,
        &runner_spans,
        MAX_BYTES,
    )
    .map_err(|e| (2, e.to_string()))
}

fn write_code_artifact(
    request: &ScanRequest,
    artifact_kind: ArtifactKind,
    pre: &ComputedIdentity,
    plan: &StorePlan,
    code_tables: &archkeel_store::CodeTables,
    limitations_recorded: bool,
) -> Result<CodeStorePublishReceipt, (u8, String)> {
    let meta = SnapshotMeta {
        artifact_kind,
        evidence_key: &pre.response.evidence_key,
        decision_key: None,
        code_key: Some(&pre.response.code_key),
        compiler_evidence_key: Some(&pre.response.compiler_evidence_key),
        eval_build: Some(&pre.response.eval_build),
        root: &pre.response.canonical_root,
        contract_revision: None,
        contract_digest: None,
        built_at_head: (!pre.response.git_head.is_empty()).then_some(&pre.response.git_head),
        built_dirty: Some(pre.response.dirty),
        system_id: None,
        system_name: None,
        limitations_recorded,
    };
    let id_req = identity_request(request, artifact_kind == ArtifactKind::Discovery);
    let receipt = write_code_store(
        plan,
        CodeStoreInput {
            meta,
            tables: code_tables,
        },
        || {
            let post = compute_with_inventory(&id_req)
                .map_err(|e| StoreError::InvalidInput(e.to_string()))?;
            if post.inventory.digest != pre.inventory.digest
                || post.response.evidence_key != pre.response.evidence_key
                || post.response.code_key != pre.response.code_key
            {
                return Err(StoreError::InvalidInput(INPUTS_CHANGED.to_owned()));
            }
            Ok(())
        },
    )
    .map_err(|e| (2, e.to_string()))?;

    Ok(CodeStorePublishReceipt {
        status: "built",
        store_path: receipt.path.display().to_string(),
        evidence_key: pre.response.evidence_key.clone(),
        code_key: pre.response.code_key.clone(),
        bytes: receipt.bytes,
        reclaimed_bytes: receipt.reclaimed_bytes,
        user_version: receipt.user_version,
    })
}

fn collect_code_scans(
    request: &ScanRequest,
    artifact_kind: ArtifactKind,
    scan_id: &Identity<'_>,
    clock: &PhaseClock,
) -> Result<CollectedCodeScans, (u8, String)> {
    if artifact_kind == ArtifactKind::Discovery {
        // Discovery Base always runs `prepare_discovery` (never `.archkeel.json` system parts),
        // so Code Discovery must use the same discovery part scheme to keep delta IDs aligned.
        let mut prepared = LanguagePrepared::prepare_discovery(
            scan_id,
            request.is_config_optional(),
            true,
            Some(clock),
        )
        .map_err(|err| {
            let refusal = match err {
                PrepareError::Input(r) | PrepareError::Configuration { refusal: r, .. } => r,
            };
            (2, refusal.to_string())
        })?;
        if request.navigates_rust() {
            prepared.navigate_rust();
        }
        prepared.disable_rustc_facts();
        let result = prepared
            .collect(Some(clock), true)
            .map_err(|e| (2, e.to_string()))?;
        let gaps = result
            .failures
            .into_iter()
            .map(|f| CodeProjectGap {
                part: Some(f.id),
                id: String::new(),
                manifest: f.manifest,
                reason: f.reason,
            })
            .collect();
        return Ok((result.scans, result.scoped, gaps));
    }
    if request.system {
        let scans = crate::scan::parts_code_scans(request, scan_id, Some(clock))
            .map_err(|e| (2, e.to_string()))?;
        return Ok((scans, true, Vec::new()));
    }

    let prepared = crate::scan_contracts::preflight_single(
        scan_id,
        MAX_BYTES,
        request.is_config_optional(),
        true,
        None,
    )
    .map_err(|e| (2, e.to_string()))?;
    let mut ready = prepared.map_err(|r| (2, r.to_string()))?;
    let config_dir = request
        .config_path()
        .rsplit_once('/')
        .map_or(".", |(d, _)| if d.is_empty() { "." } else { d });
    ready
        .collector
        .include_tests(config_dir)
        .map_err(|r| (2, r.to_string()))?;
    if request.navigates_rust() {
        ready.collector.navigate_rust();
    }
    ready.collector.disable_rustc_facts();
    ready
        .collector
        .check_inputs()
        .map_err(|r| (2, r.to_string()))?;
    let scanned = ready
        .collector
        .collect(Some(clock), true)
        .map_err(|r| (2, r.to_string()))?;
    Ok((vec![(String::new(), scanned)], false, Vec::new()))
}

fn project_explorer_parts(
    scans: &[(String, Scanned)],
    scoped: bool,
) -> Result<Vec<ProjectedCodePart<'_>>, (u8, String)> {
    let mut out = Vec::with_capacity(scans.len());
    for (id, scanned) in scans {
        let reply = &scanned.reply;
        let measures = archkeel_model::measure_facts(reply.facts()).map(|(_, rows)| rows);
        let mut exps = explorer_parts(
            Some(reply.facts_with_origin()),
            true,
            scanned.entry_points(),
            measures,
        );
        let Some(mut exp) = exps.pop() else {
            return Err((2, "explorer projection returned no part".to_owned()));
        };
        let part_id = scoped.then(|| id.clone());
        if let Some(p) = &part_id {
            exp.set_part(p.clone());
        }
        out.push((part_id, reply.facts(), exp));
    }
    Ok(out)
}

fn delta_refs_from_base_tables(tables: &BaseTables) -> BaseDeltaRefs {
    let element_ids: BTreeSet<String> = tables.element.iter().map(|e| e.id.clone()).collect();
    let mut relation_ids = BTreeSet::new();
    let mut resolved_relation_ids = BTreeSet::new();
    for rel in &tables.relation {
        if rel.resolution.as_deref() == Some("resolved") {
            resolved_relation_ids.insert(rel.id.clone());
        }
        relation_ids.insert(rel.id.clone());
    }
    let location_refs: BTreeMap<String, i64> = tables
        .location
        .iter()
        .map(|l| (l.ref_id.clone(), l.loc_id))
        .collect();
    let max_file_id = tables
        .source_file
        .iter()
        .map(|f| f.file_id)
        .max()
        .unwrap_or(0);
    BaseDeltaRefs {
        element_ids,
        relation_ids,
        resolved_relation_ids,
        location_refs,
        max_file_id,
    }
}
