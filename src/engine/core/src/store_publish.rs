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
use archkeel_store::{
    probe_store, write_base_store, ArtifactKind, BaseStoreInput, LayerKind, ProbeOutcome,
    SnapshotMeta, StoreIdentityCheck, StorePlan,
};
use serde::Serialize;
use serde_json::Value;

use crate::contract_result::Outcome as ContractOutcome;
use crate::dual_run::{Frame, RunMode};
use crate::scan::{
    decode_scan_request, run_discovery_answered, run_verification_evaluated, ContractMode,
    ScanMode, ScanRequest, MAX_BYTES,
};
use crate::store_identity::{compute_target_keys, compute_with_inventory};
use crate::store_publish_context::{
    artifact_kind_word, ensure_cache_outside_root, ensure_inventory_unchanged, identity_request,
    load_contract_enrichment, make_plan, resolve_cache_root, target_context_from_json,
};

/// Receipt emitted by `archkeel-core scan --store [<cache_root>]`.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct StorePublishReceipt {
    pub(crate) status: &'static str,
    pub(crate) store_path: String,
    pub(crate) artifact_kind: &'static str,
    pub(crate) evidence_key: String,
    pub(crate) decision_key: String,
    pub(crate) compiler_evidence_key: Option<String>,
    pub(crate) eval_build: String,
    pub(crate) bytes: u64,
    pub(crate) reclaimed_bytes: u64,
    pub(crate) user_version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) exit_code: Option<i64>,
}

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

/// Execute `scan --store` and serialize a [`StorePublishReceipt`] or structured error.
pub(crate) fn publish_base_from_request(
    input: &[u8],
    cache_override: Option<&Path>,
    clock: &PhaseClock,
) -> Result<StorePublishReceipt, (u8, String)> {
    let mut request = decode_scan_request(input).map_err(|e| (2, e.to_string()))?;
    if request.code_index {
        return Err((
            2,
            "Base --store writer does not accept code_index=true".to_owned(),
        ));
    }
    let cache_root = resolve_cache_root(cache_override).map_err(|e| (2, e))?;

    match request.mode {
        ScanMode::Contract(ContractMode::Contract) => publish_target(&request, &cache_root),
        ScanMode::Contract(ContractMode::Legacy | ContractMode::Edit) => Err((
            2,
            "Base --store writer supports verification, discovery, or contract_v2".to_owned(),
        )),
        ScanMode::Run(RunMode::Discovery) => {
            request.explorer = true;
            publish_discovery(&request, &cache_root, clock)
        }
        ScanMode::Run(RunMode::Verification) => {
            request.explorer = true;
            request.topology = true;
            publish_verification(&request, &cache_root, clock)
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "store identity check carries precomputed decision metadata"
)]
fn check_existing_base(
    plan: &StorePlan,
    final_path: &Path,
    canonical_root: &str,
    artifact_kind: ArtifactKind,
    evidence_key: &str,
    decision_key: &str,
    compiler_evidence_key: Option<&str>,
    eval_build: &str,
) -> Result<Option<StorePublishReceipt>, String> {
    let check = StoreIdentityCheck {
        canonical_root,
        layer: LayerKind::Base,
        evidence_key,
        secondary_key: decision_key,
        eval_build: Some(eval_build),
    };
    match probe_store(plan, &check).map_err(|e| e.to_string())? {
        ProbeOutcome::Hit {
            user_version,
            exit_code,
            ..
        } => {
            let bytes = fs::metadata(final_path).map(|m| m.len()).unwrap_or(0);
            Ok(Some(StorePublishReceipt {
                status: "hit",
                store_path: final_path.display().to_string(),
                artifact_kind: artifact_kind_word(artifact_kind),
                evidence_key: evidence_key.to_owned(),
                decision_key: decision_key.to_owned(),
                compiler_evidence_key: compiler_evidence_key.map(str::to_owned),
                eval_build: eval_build.to_owned(),
                bytes,
                reclaimed_bytes: 0,
                user_version,
                exit_code,
            }))
        }
        ProbeOutcome::Missing | ProbeOutcome::Incompatible { .. } => Ok(None),
    }
}

fn publish_verification(
    request: &ScanRequest,
    cache_dir: &Path,
    clock: &PhaseClock,
) -> Result<StorePublishReceipt, (u8, String)> {
    let id_req = identity_request(request, false);
    let pre = compute_with_inventory(&id_req).map_err(|e| (2, e.to_string()))?;
    let abs_cache =
        ensure_cache_outside_root(cache_dir, &pre.response.canonical_root).map_err(|e| (2, e))?;
    let (plan, final_path) = make_plan(
        &abs_cache,
        &pre.response.repo_hash,
        &pre.response.decision_key,
    );
    if let Some(hit) = check_existing_base(
        &plan,
        &final_path,
        &pre.response.canonical_root,
        ArtifactKind::Verification,
        &pre.response.evidence_key,
        &pre.response.decision_key,
        Some(&pre.response.compiler_evidence_key),
        &pre.response.eval_build,
    )
    .map_err(|e| (2, e))?
    {
        return Ok(hit);
    }

    let scan_id = Identity {
        root: &request.root,
        config: request.config_path(),
        discover_root: request.discover_root,
        git_head: Some(&pre.response.git_head),
        dirty: Some(pre.response.dirty),
    };
    let evaluated = run_verification_evaluated(request, &scan_id, Some(clock))
        .map_err(|e| (2, e.to_string()))?;
    let (ruling, engine_frame, _, _) = evaluated
        .into_ruling_and_frame(Some(clock), true)
        .map_err(|e| (2, e))?;
    let post = compute_with_inventory(&id_req).map_err(|e| (2, e.to_string()))?;
    ensure_inventory_unchanged(
        &pre.inventory.digest,
        &pre.response.decision_key,
        &post.inventory.digest,
        &post.response.decision_key,
    )?;

    let contract_meta = load_contract_enrichment(&scan_id);
    let sys_id = contract_meta.sys_id;
    let sys_name = contract_meta.sys_name;
    let context = BaseStoreContext {
        file_digests: pre.inventory.entries.clone(),
        config_path: request.config_path().to_owned(),
        contract_documents: contract_meta.documents,
        contract_components: contract_meta.components,
        contract_revision: contract_meta.revision,
    };
    let tables = prepare_base_store(&ruling, &engine_frame, &context).map_err(|e| (2, e))?;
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
    };
    let receipt = write_base_store(
        &plan,
        BaseStoreInput {
            meta,
            tables: &tables,
        },
    )
    .map_err(|e| (2, e.to_string()))?;
    Ok(built_receipt(
        ArtifactKind::Verification,
        receipt,
        pre.response.evidence_key,
        pre.response.decision_key,
        Some(pre.response.compiler_evidence_key),
        pre.response.eval_build,
        exit_code,
    ))
}

fn publish_discovery(
    request: &ScanRequest,
    cache_dir: &Path,
    clock: &PhaseClock,
) -> Result<StorePublishReceipt, (u8, String)> {
    let id_req = identity_request(request, true);
    let pre = compute_with_inventory(&id_req).map_err(|e| (2, e.to_string()))?;
    let abs_cache =
        ensure_cache_outside_root(cache_dir, &pre.response.canonical_root).map_err(|e| (2, e))?;
    let (plan, final_path) = make_plan(
        &abs_cache,
        &pre.response.repo_hash,
        &pre.response.decision_key,
    );
    if let Some(hit) = check_existing_base(
        &plan,
        &final_path,
        &pre.response.canonical_root,
        ArtifactKind::Discovery,
        &pre.response.evidence_key,
        &pre.response.decision_key,
        Some(&pre.response.compiler_evidence_key),
        &pre.response.eval_build,
    )
    .map_err(|e| (2, e))?
    {
        return Ok(hit);
    }

    let scan_id = Identity {
        root: &request.root,
        config: request.config_path(),
        discover_root: request.discover_root,
        git_head: Some(&pre.response.git_head),
        dirty: Some(pre.response.dirty),
    };
    let answered =
        run_discovery_answered(request, &scan_id, Some(clock)).map_err(|e| (2, e.to_string()))?;
    let frame_map = match answered.frame {
        Frame::Document(m) => m,
        Frame::Discovery(d) => match serde_json::to_value(d).map_err(|e| (2, e.to_string()))? {
            Value::Object(m) => m,
            _ => return Err((2, "discovery frame was not a JSON object".to_owned())),
        },
    };
    let post = compute_with_inventory(&id_req).map_err(|e| (2, e.to_string()))?;
    ensure_inventory_unchanged(
        &pre.inventory.digest,
        &pre.response.decision_key,
        &post.inventory.digest,
        &post.response.decision_key,
    )?;

    let limitations_recorded = frame_map
        .get("limitations_recorded")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let context = DiscoveryStoreContext {
        file_digests: pre.inventory.entries.clone(),
        frame: frame_map,
    };
    let tables = prepare_discovery_base_store(&context).map_err(|e| (2, e))?;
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
    };
    let receipt = write_base_store(
        &plan,
        BaseStoreInput {
            meta,
            tables: &tables,
        },
    )
    .map_err(|e| (2, e.to_string()))?;
    Ok(built_receipt(
        ArtifactKind::Discovery,
        receipt,
        pre.response.evidence_key,
        pre.response.decision_key,
        Some(pre.response.compiler_evidence_key),
        pre.response.eval_build,
        None,
    ))
}

fn publish_target(
    request: &ScanRequest,
    cache_dir: &Path,
) -> Result<StorePublishReceipt, (u8, String)> {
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
        return Err((2, "the Core refused the contract result".to_owned()));
    }
    let Some(rev) = &contract.revision else {
        return Err((2, "the Core contract result has no revision".to_owned()));
    };
    let repo_hash = sha256_hex(canonical_root.as_bytes());
    let abs_cache = ensure_cache_outside_root(cache_dir, &canonical_root).map_err(|e| (2, e))?;
    let (ev_key, dec_key, eval_build) =
        compute_target_keys(&rev.digest).map_err(|e| (2, e.to_string()))?;
    let (plan, final_path) = make_plan(&abs_cache, &repo_hash, &dec_key);
    if let Some(hit) = check_existing_base(
        &plan,
        &final_path,
        &canonical_root,
        ArtifactKind::Target,
        &ev_key,
        &dec_key,
        None,
        &eval_build,
    )
    .map_err(|e| (2, e))?
    {
        return Ok(hit);
    }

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
    };
    let receipt = write_base_store(
        &plan,
        BaseStoreInput {
            meta,
            tables: &tables,
        },
    )
    .map_err(|e| (2, e.to_string()))?;
    Ok(built_receipt(
        ArtifactKind::Target,
        receipt,
        ev_key,
        dec_key,
        None,
        eval_build,
        None,
    ))
}

fn built_receipt(
    kind: ArtifactKind,
    receipt: archkeel_store::StoreReceipt,
    evidence_key: String,
    decision_key: String,
    compiler_evidence_key: Option<String>,
    eval_build: String,
    exit_code: Option<i64>,
) -> StorePublishReceipt {
    StorePublishReceipt {
        status: "built",
        store_path: receipt.path.display().to_string(),
        artifact_kind: artifact_kind_word(kind),
        evidence_key,
        decision_key,
        compiler_evidence_key,
        eval_build,
        bytes: receipt.bytes,
        reclaimed_bytes: receipt.reclaimed_bytes,
        user_version: receipt.user_version,
        exit_code,
    }
}

fn non_empty(s: &str) -> Option<&str> {
    (!s.is_empty()).then_some(s)
}
