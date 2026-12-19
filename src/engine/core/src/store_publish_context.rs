// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Contract enrichment and Target context conversion for `store_publish`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use archkeel_contract::policy::ContractTree;
use archkeel_report::{ContractComponentInfo, TargetStoreContext};
use archkeel_runner::Identity;
use archkeel_store::{
    probe_store, ArtifactKind, LayerKind, ProbeOutcome, StoreIdentityCheck, StorePlan, StoreReceipt,
};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::scan::ScanRequest;
use crate::store_identity::{
    CheckIdentityRequest, CheckIdentityResponse, DEFAULT_MAX_CACHE_BYTES,
    DEFAULT_MAX_GENERATION_BYTES,
};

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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) code_store: Option<CodeStorePublishReceipt>,
}

pub(super) const INPUTS_CHANGED: &str =
    "The project or the ArchKeel build changed during the scan. Retry.";

pub(super) struct ContractEnrichment {
    pub(super) documents: Option<Map<String, Value>>,
    pub(super) components: Vec<ContractComponentInfo>,
    pub(super) revision: Option<String>,
    pub(super) sys_id: Option<String>,
    pub(super) sys_name: Option<String>,
}

pub(super) fn contract_enrichment(tree: &ContractTree, root: &str) -> ContractEnrichment {
    let docs = tree
        .documents()
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let root_name = root_contract_display_name(Some(&docs))
        .or_else(|| Path::new(root).file_name()?.to_str().map(str::to_owned));
    let mut sys_id = None;
    let mut sys_name = None;
    let components = crate::contract_operation::components(tree)
        .map(|(item, parent)| {
            let path = item.path().as_deref().unwrap_or_default();
            let id = item.id().as_text().to_owned();
            let name = if path.is_empty() {
                let name = root_name
                    .clone()
                    .unwrap_or_else(|| item.display_name().to_owned());
                sys_id = Some(id.clone());
                sys_name = Some(name.clone());
                name
            } else {
                item.display_name().to_owned()
            };
            ContractComponentInfo {
                id,
                path: path.to_owned(),
                parent: parent.map(str::to_owned),
                name,
            }
        })
        .collect();
    ContractEnrichment {
        documents: Some(docs),
        components,
        revision: tree
            .revision()
            .as_ref()
            .map(|revision| revision.digest().as_text().to_owned()),
        sys_id,
        sys_name,
    }
}

pub(super) fn root_contract_display_name(docs: Option<&Map<String, Value>>) -> Option<String> {
    let root = docs?.get(".archkeel.json")?.as_object()?;
    for key in ["name", "id"] {
        if let Some(s) = root.get(key).and_then(Value::as_str) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

pub(super) fn target_context_from_json(
    canonical_root: &str,
    revision_digest: String,
    revision_files: &BTreeMap<String, String>,
    doc: &Value,
) -> (TargetStoreContext, Option<String>, Option<String>) {
    let docs = doc.get("documents").and_then(Value::as_object).cloned();
    let root_name = root_contract_display_name(docs.as_ref());
    let mut components = doc
        .get("components")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut sys_id = None;
    let mut sys_name = None;
    for item in &mut components {
        let Some(obj) = item.as_object_mut() else {
            continue;
        };
        if obj.get("path").and_then(Value::as_str) == Some("") {
            let fallback = obj
                .get("id")
                .and_then(Value::as_str)
                .or_else(|| obj.get("name").and_then(Value::as_str))
                .unwrap_or_default()
                .to_owned();
            let resolved = root_name.clone().unwrap_or(fallback);
            obj.insert("name".to_owned(), Value::String(resolved.clone()));
            sys_id = obj.get("id").and_then(Value::as_str).map(str::to_owned);
            sys_name = Some(resolved);
        }
    }
    let ctx = TargetStoreContext {
        revision_digest,
        revision_files: revision_files.clone(),
        canonical_root: canonical_root.to_owned(),
        components,
        requires: doc
            .get("requires")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        layers: doc
            .get("layers")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        rules: doc
            .get("rules")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        declarations: doc.get("declarations").cloned().filter(|v| !v.is_null()),
        documents: docs,
        holds: doc
            .get("holds")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
    };
    (ctx, sys_id, sys_name)
}

pub(super) fn resolve_cache_root(override_path: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(dir) = override_path {
        return Ok(dir.to_path_buf());
    }
    if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(xdg).join("archkeel").join("explorer"));
    }
    let home = std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "cannot resolve Explorer cache directory without HOME".to_owned())?;
    Ok(PathBuf::from(home)
        .join(".cache")
        .join("archkeel")
        .join("explorer"))
}

pub(super) fn ensure_cache_outside_root(
    cache_root: &Path,
    canonical_root: &str,
) -> Result<PathBuf, String> {
    fs::create_dir_all(cache_root).map_err(|e| e.to_string())?;
    let abs_cache = fs::canonicalize(cache_root).map_err(|e| e.to_string())?;
    let abs_root = fs::canonicalize(canonical_root).map_err(|e| e.to_string())?;
    if abs_cache.starts_with(&abs_root) {
        return Err("the Explorer cache must be outside the project root".to_owned());
    }
    Ok(abs_cache)
}

pub(super) fn make_plan(
    cache_root: &Path,
    repo_hash: &str,
    decision_key: &str,
) -> (StorePlan, PathBuf) {
    make_layer_plan(cache_root, repo_hash, &format!("{decision_key}.sqlite3"))
}

pub(super) fn make_code_plan(
    cache_root: &Path,
    repo_hash: &str,
    evidence_key: &str,
    code_key: &str,
) -> (StorePlan, PathBuf) {
    make_layer_plan(
        cache_root,
        repo_hash,
        &format!("{evidence_key}--code-{code_key}.sqlite3"),
    )
}

fn make_layer_plan(cache_root: &Path, repo_hash: &str, filename: &str) -> (StorePlan, PathBuf) {
    let final_path = cache_root.join(repo_hash).join(filename);
    let plan = StorePlan {
        cache_root: cache_root.to_path_buf(),
        repo_hash: repo_hash.to_owned(),
        final_path: final_path.clone(),
        max_cache_bytes: DEFAULT_MAX_CACHE_BYTES,
        max_generation_bytes: DEFAULT_MAX_GENERATION_BYTES,
    };
    (plan, final_path)
}

pub(super) fn artifact_kind_word(kind: ArtifactKind) -> &'static str {
    match kind {
        ArtifactKind::Verification => "verification",
        ArtifactKind::Discovery => "discovery",
        ArtifactKind::Target => "target",
    }
}

pub(super) fn scan_identity<'a>(
    request: &'a ScanRequest,
    checked: &'a CheckIdentityResponse,
) -> Identity<'a> {
    Identity {
        root: &request.root,
        config: request.config_path(),
        discover_root: request.discover_root,
        git_head: Some(&checked.git_head),
        dirty: Some(checked.dirty),
    }
}

pub(super) fn identity_request(request: &ScanRequest, discovery: bool) -> CheckIdentityRequest {
    CheckIdentityRequest {
        root: request.root.clone(),
        config: request.config.clone(),
        config_optional: request.config_optional,
        discover_root: request.discover_root,
        system: request.system,
        discovery,
        rust_navigation: request.rust_navigation,
        cache_root: None,
        expected_evidence_key: None,
        expected_decision_key: None,
        expected_code_key: None,
        compare_snapshot: None,
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "store identity check carries precomputed decision metadata"
)]
pub(super) fn check_existing_base(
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
                code_store: None,
            }))
        }
        ProbeOutcome::Missing | ProbeOutcome::Incompatible { .. } => Ok(None),
    }
}

pub(super) fn built_receipt(
    kind: ArtifactKind,
    receipt: StoreReceipt,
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
        code_store: None,
    }
}

pub(super) fn non_empty(s: &str) -> Option<&str> {
    (!s.is_empty()).then_some(s)
}

pub(super) fn ensure_inventory_unchanged(
    pre_inv: &str,
    pre_dec: &str,
    post_inv: &str,
    post_dec: &str,
) -> Result<(), (u8, String)> {
    if post_inv != pre_inv || post_dec != pre_dec {
        return Err((2, INPUTS_CHANGED.to_owned()));
    }
    Ok(())
}
