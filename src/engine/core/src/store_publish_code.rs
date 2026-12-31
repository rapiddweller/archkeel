// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Code-layer persistent SQLite publication via `archkeel-core scan --store`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::store_identity::make_code_plan;
use crate::store_publish_context::{
    identity_request, scan_identity, CodeStorePublishReceipt, INPUTS_CHANGED,
};
use archkeel_facts::envelope::Facts;
use archkeel_report::{
    collect_definition_body_spans, explorer_parts, prepare_code_store, CodePartInput,
    CodeProjectGap, CodeStoreContext, ExplorerPart,
};
use archkeel_runner::{
    definition_body_digests, ContractFiles, DefinitionBodySpan, Identity, LanguagePrepared,
    PhaseClock, PrepareError, Scanned,
};
use archkeel_store::{
    probe_store, read_base_index, write_code_store, ArtifactKind, CodeStoreInput, LayerKind,
    ProbeOutcome, SnapshotMeta, StoreError, StoreIdentityCheck, StorePlan,
};

use crate::phase_timings::{StoreLayer, StorePhase, StoreTiming};
use crate::scan::{ScanRequest, MAX_BYTES};
use crate::store_identity::{compute_with_inventory, ComputedIdentity};

type CollectedCodeScans = (Vec<(String, Scanned)>, bool, Vec<CodeProjectGap>);
type ProjectedCodePart<'a> = (Option<String>, &'a Facts, ExplorerPart);

/// Probe or build and atomically publish `<evidence_key>--code-<code_key>.sqlite3`.
pub(crate) fn publish_code_layer(
    request: &ScanRequest,
    artifact_kind: ArtifactKind,
    abs_cache: &Path,
    pre: &ComputedIdentity,
    base_plan: &StorePlan,
    clock: &PhaseClock,
) -> Result<CodeStorePublishReceipt, (u8, String)> {
    let mut timing = StoreTiming::new(request.timings.then_some(clock), StoreLayer::Code);
    let (plan, final_path) = make_code_plan(
        abs_cache,
        &pre.response.repo_hash,
        &pre.response.evidence_key,
        &pre.response.code_key,
    );
    if let Some(hit) = probe_existing_code(&plan, &final_path, pre)? {
        timing.record(StorePhase::ProbeHit);
        return Ok(hit);
    }

    timing.record(StorePhase::ProbeMiss);
    let scan_id = scan_identity(request, &pre.response);
    let (scans, scoped, project_gaps) =
        collect_code_scans(request, artifact_kind, &scan_id, pre, clock)?;
    timing.record(StorePhase::PrepareAndCollect);
    for (part, scan) in &scans {
        timing.part(scoped.then_some(part.as_str()), scan);
    }
    let projected = project_explorer_parts(&scans, scoped)?;
    timing.record(StorePhase::ProjectExplorer);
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
    timing.record(StorePhase::BodyDigests);
    let base_index = read_base_index(base_plan).map_err(|e| (2, e.to_string()))?;
    timing.record(StorePhase::ReadBaseIndex);
    let ctx = CodeStoreContext {
        file_digests: &pre.inventory.entries,
        body_digests: &body_digests,
        base_index: &base_index,
        project_gaps: &project_gaps,
    };
    let code_tables = prepare_code_store(&part_inputs, &ctx).map_err(|e| (2, e))?;
    let limitations_recorded = !scans.is_empty()
        && project_gaps.is_empty()
        && scans
            .iter()
            .all(|(_, s)| s.reply.facts().limitations.is_some());

    timing.record(StorePhase::ProjectStoreRows);
    let result = write_code_artifact(
        request,
        artifact_kind,
        pre,
        &plan,
        &code_tables,
        limitations_recorded,
        clock,
    );
    timing.record(StorePhase::PublishStoreWithInputRecheck);
    result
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
    clock: &PhaseClock,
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
        config_path: request.config_path(),
        system_mode: request.system,
    };
    let id_req = identity_request(request, artifact_kind == ArtifactKind::Discovery);
    let timing = StoreTiming::new(request.timings.then_some(clock), StoreLayer::Code);
    let receipt = write_code_store(
        plan,
        CodeStoreInput {
            meta,
            tables: code_tables,
        },
        || {
            let started = timing.begin_input_recheck();
            let post = compute_with_inventory(&id_req)
                .map_err(|e| StoreError::InvalidInput(e.to_string()))?;
            timing.input_rechecked(started);
            if post.inventory.digest != pre.inventory.digest
                || post.response.evidence_key != pre.response.evidence_key
                || post.response.code_key != pre.response.code_key
            {
                return Err(StoreError::InvalidInput(INPUTS_CHANGED.to_owned()));
            }
            Ok(())
        },
    )
    .map_err(|e| (2, format_code_store_error(e)))?;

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

pub(crate) fn format_code_store_error(err: StoreError) -> String {
    match err {
        StoreError::SizeLimitExceeded(_, limit_bytes, true) => format!(
            "The call index of this project is larger than the limit of {}. \
             Definitions still work. Name fewer source folders in archkeel.toml to get callers.",
            format_byte_limit(limit_bytes),
        ),
        StoreError::SizeLimitExceeded(_, limit_bytes, false) => format!(
            "The call index of this project could not be written because it exceeds the limit of {} \
             or the disk is full. Definitions still work. Name fewer source folders in archkeel.toml \
             to get callers, or free disk space.",
            format_byte_limit(limit_bytes),
        ),
        other => other.to_string(),
    }
}

fn format_byte_limit(bytes: u64) -> String {
    for (unit, label) in [(1024 << 20, "GiB"), (1 << 20, "MiB"), (1 << 10, "KiB")] {
        if bytes >= unit && bytes.is_multiple_of(unit) {
            return format!("{} {label}", bytes / unit);
        }
    }
    format!("{bytes} bytes")
}

fn collect_code_scans(
    request: &ScanRequest,
    artifact_kind: ArtifactKind,
    scan_id: &Identity<'_>,
    pre: &ComputedIdentity,
    clock: &PhaseClock,
) -> Result<CollectedCodeScans, (u8, String)> {
    if artifact_kind == ArtifactKind::Discovery {
        // Discovery Base always runs `prepare_discovery` (never `.archkeel.json` system parts),
        // so Code Discovery must use the same discovery part scheme to keep delta IDs aligned.
        let directories =
            ContractFiles::directory(scan_id, MAX_BYTES, Some(pre.inventory.listing.clone()))
                .map_err(|refusal| (2, refusal.to_string()))?;
        let prepared = LanguagePrepared::prepare_discovery(
            scan_id,
            &directories,
            request.is_config_optional(),
            Some(request.index_options()),
            Some(clock),
        )
        .map_err(|err| {
            let refusal = match err {
                PrepareError::Input(r) | PrepareError::Configuration { refusal: r, .. } => r,
            };
            (2, refusal.to_string())
        })?;
        let result = prepared
            .collect_code(Some(clock))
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
        let auth = pre.contract().map_err(|e| (2, e.to_string()))?;
        let scans = crate::scan::parts_code_scans(
            auth,
            request,
            scan_id,
            &pre.inventory.listing,
            Some(clock),
        )
        .map_err(|e| (2, e.to_string()))?;
        return Ok((scans, true, Vec::new()));
    }

    let prepared = crate::scan_contracts::preflight_single(
        scan_id,
        MAX_BYTES,
        request.is_config_optional(),
        true,
        Some(&pre.inventory.listing),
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
        .include_tests(config_dir, request.index_options())
        .map_err(|r| (2, r.to_string()))?;
    let scanned = ready
        .collector
        .collect_code(Some(clock))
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
