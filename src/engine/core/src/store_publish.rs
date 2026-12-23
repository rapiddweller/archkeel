// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Base-layer persistent SQLite publication via `archkeel-core scan --store [<cache_root>]`.

use std::fs;
use std::path::{Path, PathBuf};

use archkeel_facts::identity::sha256_hex;
use archkeel_report::{
    prepare_base_store, prepare_discovery_base_store, prepare_target_store, BaseStoreContext,
    DiscoveryStoreContext,
};
use archkeel_runner::{Identity, PhaseClock};
use archkeel_store::{write_base_store, ArtifactKind, BaseStoreInput, SnapshotMeta, StorePlan};
use serde::Serialize;
use serde_json::Value;

use crate::contract_result::{Issue as ContractIssue, Outcome as ContractOutcome};
use crate::dual_run::{Frame, RunMode};
use crate::phase_timings::{StoreLayer, StorePhase, StoreTiming};
use crate::scan::{
    decode_store_scan_request, run_discovery_answered, run_verification_evaluated, ContractMode,
    ScanMode, ScanRequest, MAX_BYTES,
};
use crate::store_identity::{
    compute_target_keys, compute_with_inventory, probe_base, verification_inputs, BaseUse,
    CheckIdentityRequest, ComputedIdentity,
};
use crate::store_publish_code::publish_code_layer;
use crate::store_publish_context::{
    base_receipt, built_receipt, contract_enrichment, ensure_cache_outside_root,
    ensure_inventory_unchanged, identity_request, non_empty, resolve_cache_root, scan_identity,
    target_context_from_json, StorePublishReceipt,
};

type CodeStage = (ArtifactKind, PathBuf, ComputedIdentity, StorePlan);

/// Parse `scan --store` / `scan --store <path>` / `scan --store=<path>` CLI arguments.
pub(crate) fn parse_store_args(arguments: &[String]) -> Option<Option<PathBuf>> {
    match arguments {
        [cmd, flag] if cmd == "scan" && flag == "--store" => Some(None),
        [cmd, flag, dir] if cmd == "scan" && flag == "--store" => Some(Some(PathBuf::from(dir))),
        [cmd, flag] if cmd == "scan" => flag
            .strip_prefix("--store=")
            .filter(|p| !p.is_empty())
            .map(|p| Some(PathBuf::from(p))),
        _ => None,
    }
}

/// Structured response emitted by `archkeel-core scan --store`.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub(crate) enum StorePublishOutput {
    Published(Box<StorePublishReceipt>),
    Refused {
        status: &'static str,
        issues: Vec<ContractIssue>,
    },
}

/// Execute `scan --store` and serialize a [`StorePublishOutput`] or structured error.
pub(crate) fn publish_base_from_request(
    input: &[u8],
    cache_override: Option<&Path>,
    clock: &PhaseClock,
) -> Result<StorePublishOutput, (u8, String)> {
    let request = decode_store_scan_request(input).map_err(|e| (2, e.to_string()))?;
    let cache_root = resolve_cache_root(cache_override).map_err(|e| (2, e))?;
    let mut base_request = request.clone();
    base_request.code_index = false;
    base_request.rust_navigation = None;

    let (mut receipt, code_stage) = match base_request.mode {
        ScanMode::Contract(ContractMode::Contract) => {
            match publish_target(&base_request, &cache_root)? {
                StorePublishOutput::Published(r) => (*r, None),
                refused @ StorePublishOutput::Refused { .. } => return Ok(refused),
            }
        }
        ScanMode::Contract(ContractMode::Legacy | ContractMode::Edit) => {
            return Err((
                2,
                "Base --store writer supports verification, discovery, or contract_v2".to_owned(),
            ));
        }
        ScanMode::Run(RunMode::Discovery) => {
            base_request.explorer = true;
            publish_discovery(&base_request, &request, &cache_root, clock)?
        }
        ScanMode::Run(RunMode::Verification) => {
            base_request.explorer = true;
            base_request.topology = true;
            publish_verification(&base_request, &request, &cache_root, clock)?
        }
    };
    if request.code_index {
        if let Some((kind, abs_cache, pre, base_plan)) = code_stage {
            receipt.code_store = Some(publish_code_layer(
                &request, kind, &abs_cache, &pre, &base_plan, clock,
            )?);
        }
    }
    Ok(StorePublishOutput::Published(Box::new(receipt)))
}

struct BaseBuildPlan {
    id_req: CheckIdentityRequest,
    pre: ComputedIdentity,
    abs_cache: PathBuf,
    plan: StorePlan,
}

enum BaseProbe {
    Hit(Box<StorePublishReceipt>, Box<CodeStage>),
    Build(Box<BaseBuildPlan>),
}

fn probe_base_stage(
    full_request: &ScanRequest,
    discovery: bool,
    kind: ArtifactKind,
    cache_dir: &Path,
) -> Result<BaseProbe, (u8, String)> {
    let id_req = identity_request(full_request, discovery);
    let pre = compute_with_inventory(&id_req).map_err(|e| (2, e.to_string()))?;
    let abs_cache =
        ensure_cache_outside_root(cache_dir, &pre.response.canonical_root).map_err(|e| (2, e))?;
    let identity = &pre.response;
    let usage = if discovery || full_request.code_index {
        BaseUse::Content
    } else {
        BaseUse::VerifyRevision(&identity.git_head)
    };
    let base = probe_base(
        &abs_cache,
        &identity.repo_hash,
        &identity.canonical_root,
        &identity.evidence_key,
        &identity.decision_key,
        &identity.eval_build,
        usage,
    )
    .map_err(|e| (2, e.to_string()))?;
    let hit = base_receipt(
        &base,
        kind,
        &identity.evidence_key,
        &identity.decision_key,
        Some(&identity.compiler_evidence_key),
        &identity.eval_build,
    );
    let plan = base.plan;
    if let Some(hit) = hit {
        return Ok(BaseProbe::Hit(
            Box::new(hit),
            Box::new((kind, abs_cache, pre, plan)),
        ));
    }
    Ok(BaseProbe::Build(Box::new(BaseBuildPlan {
        id_req,
        pre,
        abs_cache,
        plan,
    })))
}

fn publish_verification(
    request: &ScanRequest,
    full_request: &ScanRequest,
    cache_dir: &Path,
    clock: &PhaseClock,
) -> Result<(StorePublishReceipt, Option<CodeStage>), (u8, String)> {
    let mut timing = StoreTiming::new(
        request.timings.then_some(clock),
        StoreLayer::BaseVerification,
    );
    let BaseBuildPlan {
        id_req,
        mut pre,
        abs_cache,
        plan,
    } = match probe_base_stage(full_request, false, ArtifactKind::Verification, cache_dir)? {
        BaseProbe::Hit(hit, stage) => {
            timing.record(StorePhase::IdentityAndProbeHit);
            return Ok((*hit, Some(*stage)));
        }
        BaseProbe::Build(build) => *build,
    };

    timing.record(StorePhase::IdentityAndProbeMiss);

    let scan_id = scan_identity(request, &pre.response);
    let auth = pre
        .verification
        .take()
        .ok_or_else(|| (2, "verification needs a contract tree".to_owned()))?;
    let mut evaluated = run_verification_evaluated(*auth, request, &scan_id, Some(clock))
        .map_err(|e| (2, e.to_string()))?;
    let (explorer, locations) = evaluated.take_records();
    let (_, engine_frame, _, phases) = evaluated
        .into_ruling_and_frame(Some(clock), true)
        .map_err(|e| (2, e))?;
    timing.record(StorePhase::VerificationFrame);
    timing.evaluation(&phases);
    let post = compute_with_inventory(&id_req).map_err(|e| (2, e.to_string()))?;
    ensure_inventory_unchanged(&pre, &post)?;
    timing.record(StorePhase::RecheckInputs);

    // The recheck bound these documents to the decision. A separate read can see a later edit.
    pre.verification = post.verification;
    let auth = pre.contract().map_err(|e| (2, e.to_string()))?;
    let contract_meta = contract_enrichment(&auth.tree, &pre.inventory.canonical_root);
    let sys_id = contract_meta.sys_id;
    let sys_name = contract_meta.sys_name;
    let context = BaseStoreContext {
        // Code still needs the original inventory without the contract documents.
        file_digests: verification_inputs(post.inventory.entries, Some(auth)),
        contract_documents: contract_meta.documents,
        contract_components: contract_meta.components,
        contract_revision: contract_meta.revision,
    };
    timing.record(StorePhase::PrepareBaseProjection);
    let tables =
        prepare_base_store(&engine_frame, &context, &explorer, &locations).map_err(|e| (2, e))?;
    timing.record(StorePhase::ProjectStoreRows);
    let exit_code = tables.verification_summary.as_ref().map(|v| v.exit_code);
    let frame_doc = engine_frame.into_document();
    let contract_digest = frame_doc
        .get("contract_digest")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let limitations_recorded = frame_doc
        .get("limitations_recorded")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let meta = SnapshotMeta {
        artifact_kind: ArtifactKind::Verification,
        evidence_key: &pre.response.evidence_key,
        decision_key: Some(&pre.response.decision_key),
        code_key: None,
        compiler_evidence_key: Some(&pre.response.compiler_evidence_key),
        eval_build: Some(&pre.response.eval_build),
        root: &pre.response.canonical_root,
        contract_revision: pre.response.contract_revision.as_deref(),
        contract_digest: contract_digest.as_deref(),
        built_at_head: non_empty(&pre.response.git_head),
        built_dirty: Some(pre.response.dirty),
        system_id: sys_id.as_deref(),
        system_name: sys_name.as_deref(),
        limitations_recorded,
        config_path: request.config_path(),
        system_mode: request.system,
    };
    timing.record(StorePhase::PrepareStoreMetadata);
    let receipt = write_base_store(
        &plan,
        BaseStoreInput {
            meta,
            tables: &tables,
        },
    )
    .map_err(|e| (2, e.to_string()))?;
    timing.record(StorePhase::PublishStore);
    let receipt = built_receipt(
        ArtifactKind::Verification,
        receipt,
        pre.response.evidence_key.clone(),
        pre.response.decision_key.clone(),
        Some(pre.response.compiler_evidence_key.clone()),
        pre.response.eval_build.clone(),
        exit_code,
    );
    Ok((
        receipt,
        Some((ArtifactKind::Verification, abs_cache, pre, plan)),
    ))
}

fn publish_discovery(
    request: &ScanRequest,
    full_request: &ScanRequest,
    cache_dir: &Path,
    clock: &PhaseClock,
) -> Result<(StorePublishReceipt, Option<CodeStage>), (u8, String)> {
    let mut timing = StoreTiming::new(request.timings.then_some(clock), StoreLayer::BaseDiscovery);
    let BaseBuildPlan {
        id_req,
        pre,
        abs_cache,
        plan,
    } = match probe_base_stage(full_request, true, ArtifactKind::Discovery, cache_dir)? {
        BaseProbe::Hit(hit, stage) => {
            timing.record(StorePhase::IdentityAndProbeHit);
            return Ok((*hit, Some(*stage)));
        }
        BaseProbe::Build(build) => *build,
    };

    timing.record(StorePhase::IdentityAndProbeMiss);

    let scan_id = scan_identity(request, &pre.response);
    let answered =
        run_discovery_answered(request, &scan_id, Some(clock)).map_err(|e| (2, e.to_string()))?;
    let (frame_map, (explorer, locations)) = match answered.frame {
        Frame::Document(m) => (m, Default::default()),
        Frame::Discovery(mut d) => {
            let records = d.take_records();
            match serde_json::to_value(d).map_err(|e| (2, e.to_string()))? {
                Value::Object(m) => (m, records),
                _ => return Err((2, "discovery frame was not a JSON object".to_owned())),
            }
        }
    };
    timing.record(StorePhase::DiscoveryFrame);
    let post = compute_with_inventory(&id_req).map_err(|e| (2, e.to_string()))?;
    ensure_inventory_unchanged(&pre, &post)?;
    timing.record(StorePhase::RecheckInputs);

    let limitations_recorded = frame_map
        .get("limitations_recorded")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let context = DiscoveryStoreContext {
        file_digests: post.inventory.entries,
        frame: frame_map,
    };
    let tables =
        prepare_discovery_base_store(context, &explorer, &locations).map_err(|e| (2, e))?;
    let meta = SnapshotMeta {
        artifact_kind: ArtifactKind::Discovery,
        evidence_key: &pre.response.evidence_key,
        decision_key: Some(&pre.response.decision_key),
        code_key: None,
        compiler_evidence_key: Some(&pre.response.compiler_evidence_key),
        eval_build: Some(&pre.response.eval_build),
        root: &pre.response.canonical_root,
        contract_revision: None,
        contract_digest: None,
        built_at_head: non_empty(&pre.response.git_head),
        built_dirty: Some(pre.response.dirty),
        system_id: None,
        system_name: None,
        limitations_recorded,
        config_path: request.config_path(),
        system_mode: request.system,
    };
    timing.record(StorePhase::ProjectStoreRows);
    let receipt = write_base_store(
        &plan,
        BaseStoreInput {
            meta,
            tables: &tables,
        },
    )
    .map_err(|e| (2, e.to_string()))?;
    timing.record(StorePhase::PublishStore);
    let receipt = built_receipt(
        ArtifactKind::Discovery,
        receipt,
        pre.response.evidence_key.clone(),
        pre.response.decision_key.clone(),
        Some(pre.response.compiler_evidence_key.clone()),
        pre.response.eval_build.clone(),
        None,
    );
    Ok((
        receipt,
        Some((ArtifactKind::Discovery, abs_cache, pre, plan)),
    ))
}

fn publish_target(
    request: &ScanRequest,
    cache_dir: &Path,
) -> Result<StorePublishOutput, (u8, String)> {
    let identity = Identity {
        root: &request.root,
        config: request.config_path(),
        discover_root: request.discover_root,
        git_head: request.git_head.as_deref(),
        dirty: request.dirty,
    };
    let canonical_root = if request.discover_root {
        archkeel_runner::snapshot_digests(&identity, &[])
            .map_err(|e| (2, e.to_string()))?
            .canonical_root
    } else {
        fs::canonicalize(&request.root)
            .map_err(|e| (2, e.to_string()))?
            .display()
            .to_string()
    };
    let contract = crate::contract_operation::read(&identity, MAX_BYTES);
    if !matches!(contract.outcome, ContractOutcome::Completed) || !contract.issues.is_empty() {
        return Ok(StorePublishOutput::Refused {
            status: "refused",
            issues: contract.issues,
        });
    }
    let Some(rev) = &contract.revision else {
        return Err((2, "the Core contract result has no revision".to_owned()));
    };
    let repo_hash = sha256_hex(canonical_root.as_bytes());
    let abs_cache = ensure_cache_outside_root(cache_dir, &canonical_root).map_err(|e| (2, e))?;
    let (ev_key, dec_key, eval_build) =
        compute_target_keys(&rev.digest).map_err(|e| (2, e.to_string()))?;
    let base = probe_base(
        &abs_cache,
        &repo_hash,
        &canonical_root,
        &ev_key,
        &dec_key,
        &eval_build,
        BaseUse::Content,
    )
    .map_err(|e| (2, e.to_string()))?;
    if let Some(hit) = base_receipt(
        &base,
        ArtifactKind::Target,
        &ev_key,
        &dec_key,
        None,
        &eval_build,
    ) {
        return Ok(StorePublishOutput::Published(Box::new(hit)));
    }

    let plan = base.plan;
    let doc = serde_json::to_value(&contract).map_err(|e| (2, e.to_string()))?;
    let (target_ctx, sys_id, sys_name) =
        target_context_from_json(&canonical_root, rev.digest.clone(), &rev.files, &doc);
    let tables = prepare_target_store(&target_ctx).map_err(|e| (2, e))?;
    let meta = SnapshotMeta {
        artifact_kind: ArtifactKind::Target,
        evidence_key: &ev_key,
        decision_key: Some(&dec_key),
        code_key: None,
        compiler_evidence_key: None,
        eval_build: Some(&eval_build),
        root: &canonical_root,
        contract_revision: Some(&rev.digest),
        contract_digest: None,
        built_at_head: contract.git_head.as_deref(),
        built_dirty: contract.dirty,
        system_id: sys_id.as_deref(),
        system_name: sys_name.as_deref(),
        limitations_recorded: true,
        config_path: request.config_path(),
        system_mode: request.system,
    };
    let receipt = write_base_store(
        &plan,
        BaseStoreInput {
            meta,
            tables: &tables,
        },
    )
    .map_err(|e| (2, e.to_string()))?;
    Ok(StorePublishOutput::Published(Box::new(built_receipt(
        ArtifactKind::Target,
        receipt,
        ev_key,
        dec_key,
        None,
        eval_build,
        None,
    ))))
}
