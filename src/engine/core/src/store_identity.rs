// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Layered store identity keys (`evidence_key`, `code_key`, `decision_key`) and `check-identity`.

#[path = "store_identity_policy.rs"]
mod policy;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use archkeel_facts::identity::sha256_hex;
use archkeel_runner::{scope_toolchain_identity, Identity, PhaseClock, SourceInventory};
use archkeel_store::{
    probe_store, LayerKind, ProbeOutcome, StoreIdentityCheck, StorePlan, CURRENT_STORE_FORMAT,
};
use serde::{Deserialize, Serialize};

use crate::phase_timings::{StoreLayer, StorePhase, StoreTiming};
use crate::refusal::Error;
use crate::scan_contracts::AuthoritativeTree;
use policy::{compute_discovery_inputs, compute_verification_inputs, hash_json, PolicyQuery};

pub(crate) const DEFAULT_MAX_CACHE_BYTES: u64 = 2 * (1024 << 20);
pub(crate) const DEFAULT_MAX_GENERATION_BYTES: u64 = 1024 << 20;

/// Request payload for `archkeel-core check-identity`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CheckIdentityRequest {
    pub(crate) root: String,
    #[serde(default)]
    pub(crate) config: Option<String>,
    #[serde(default)]
    pub(crate) config_optional: bool,
    #[serde(default)]
    pub(crate) discover_root: bool,
    #[serde(default)]
    pub(crate) system: bool,
    #[serde(default)]
    pub(crate) discovery: bool,
    #[serde(default)]
    pub(crate) rust_navigation: Option<bool>,
    #[serde(default)]
    pub(crate) cache_root: Option<String>,
    #[serde(default)]
    pub(crate) expected_evidence_key: Option<String>,
    #[serde(default)]
    pub(crate) expected_decision_key: Option<String>,
    #[serde(default)]
    pub(crate) expected_code_key: Option<String>,
    #[serde(default)]
    pub(crate) compare_snapshot: Option<PathBuf>,
    /// Write the time of the check on the store timing channel (standard error).
    #[serde(default)]
    pub(crate) timings: bool,
}

impl CheckIdentityRequest {
    fn config_path(&self) -> &str {
        match self.config.as_deref() {
            Some(path) if !path.is_empty() => path,
            _ => "archkeel.toml",
        }
    }

    fn is_config_optional(&self) -> bool {
        self.config_optional || self.config.as_deref().is_none_or(str::is_empty)
    }
}

/// Probe result for one persistent store layer.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct StoreProbeReport {
    pub(crate) status: &'static str,
    pub(crate) path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) user_version: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) built_at_head: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) built_dirty: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) reason: Option<String>,
}

/// Output payload for `archkeel-core check-identity`.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct CheckIdentityResponse {
    pub(crate) store_format: u32,
    pub(crate) canonical_root: String,
    pub(crate) repo_hash: String,
    pub(crate) evidence_key: String,
    pub(crate) code_key: String,
    pub(crate) decision_key: String,
    pub(crate) compiler_evidence_key: String,
    pub(crate) eval_build: String,
    pub(crate) git_head: String,
    pub(crate) dirty: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) contract_revision: Option<String>,
    pub(crate) source_digests_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) changed_inputs: Option<ChangedPaths>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) matches_expected_evidence: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) matches_expected_decision: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) matches_expected_code: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) base_store: Option<StoreProbeReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) code_store: Option<StoreProbeReport>,
}

/// Answer one `archkeel-core check-identity` JSON request.
pub(crate) fn answer(input: &[u8], clock: &PhaseClock) -> Result<CheckIdentityResponse, String> {
    let request: CheckIdentityRequest =
        serde_json::from_slice(input).map_err(|err| format!("invalid identity request: {err}"))?;
    let mut timing = StoreTiming::new(request.timings.then_some(clock), StoreLayer::Identity);
    let computed = compute(&request);
    timing.record(StorePhase::CheckIdentity);
    computed.map_err(|err| match err {
        Error::Refused(failure)
            if failure.kind == archkeel_runner::RefusalKind::GitHeadUnavailable =>
        {
            "the Explorer needs a Git work tree with a commit".to_owned()
        }
        other => other.to_string(),
    })
}

/// Fields of a nonempty change summary on the check-identity wire.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct ChangedPaths {
    first_path: String,
    count: usize,
}

/// Computed identity plus source file digest map and raw inventory digest.
pub(crate) struct ComputedIdentity {
    pub(crate) response: CheckIdentityResponse,
    pub(crate) inventory: SourceInventory,
    pub(crate) verification: Option<Box<AuthoritativeTree>>,
}

impl ComputedIdentity {
    pub(crate) fn contract(&self) -> Result<&AuthoritativeTree, Error> {
        self.verification
            .as_deref()
            .ok_or_else(|| Error::contract("verification needs a contract tree"))
    }
}

pub(crate) fn verification_inputs(
    mut files: BTreeMap<String, String>,
    contract: Option<&AuthoritativeTree>,
) -> BTreeMap<String, String> {
    if let Some(contract) = contract {
        files.extend(crate::scan::contract_files(
            archkeel_contract::policy::NODE_FILE,
            &contract.usable,
        ));
    }
    files
}

fn identity_inputs(request: &CheckIdentityRequest) -> Result<policy::ComputedInputs<'_>, Error> {
    let config_path = request.config_path();
    let config_optional = request.is_config_optional();
    let identity = Identity {
        root: &request.root,
        config: config_path,
        discover_root: request.discover_root,
        git_head: None,
        dirty: None,
    };
    let query = PolicyQuery {
        system: request.system,
        discover_root: request.discover_root,
        config_path,
        config_optional,
    };
    if request.discovery {
        compute_discovery_inputs(&query, &identity)
    } else {
        compute_verification_inputs(&query, &identity)
    }
}

/// Compute `evidence_key`, `code_key`, `decision_key`, live Git state, and source inventory.
pub(crate) fn compute_with_inventory(
    request: &CheckIdentityRequest,
) -> Result<ComputedIdentity, Error> {
    let policy::ComputedInputs {
        mut inventory,
        collection_policy,
        contract_revision,
        provenance_digest,
        verification,
    } = identity_inputs(request)?;
    let tools = scope_toolchain_identity(
        collection_policy.parts.iter().map(|part| &part.policy),
        &mut inventory,
        archkeel_runner::CodeIndex {
            navigation: request.rust_navigation,
        },
    )
    .map_err(Error::Refused)?;
    let build_id = build_digest();
    let evidence_key = hash_json(&(
        CURRENT_STORE_FORMAT,
        &build_id,
        &inventory.digest,
        &tools.base,
        &collection_policy,
    ))?;
    let code_key = hash_json(&(CURRENT_STORE_FORMAT, &evidence_key, &build_id, &tools.code))?;
    let win_digest = window_reviews_env_digest();
    let decision_key = hash_json(&(
        CURRENT_STORE_FORMAT,
        &build_id,
        &evidence_key,
        &contract_revision,
        &provenance_digest,
        &win_digest,
        &tools.compiler,
    ))?;
    let repo_hash = sha256_hex(inventory.canonical_root.as_bytes());
    let (base_store, code_store) = match request.cache_root.as_deref() {
        Some(cache_root) => probe_layers(
            Path::new(cache_root),
            &repo_hash,
            &inventory,
            &evidence_key,
            &decision_key,
            &code_key,
            &build_id,
        )?,
        None => (None, None),
    };
    let response = CheckIdentityResponse {
        store_format: CURRENT_STORE_FORMAT,
        canonical_root: inventory.canonical_root.clone(),
        repo_hash,
        matches_expected_evidence: request
            .expected_evidence_key
            .as_deref()
            .map(|exp| exp == evidence_key),
        matches_expected_decision: request
            .expected_decision_key
            .as_deref()
            .map(|exp| exp == decision_key),
        matches_expected_code: request
            .expected_code_key
            .as_deref()
            .map(|exp| exp == code_key),
        evidence_key,
        code_key,
        decision_key,
        // Preserve the existing check-identity wire encoding at the boundary.
        compiler_evidence_key: tools.compiler.unwrap_or_else(|| "none".to_owned()),
        eval_build: build_id,
        git_head: inventory.git_head.clone(),
        dirty: inventory.dirty,
        contract_revision,
        source_digests_count: inventory.file_count,
        changed_inputs: None,
        base_store,
        code_store,
    };
    Ok(ComputedIdentity {
        response,
        inventory,
        verification,
    })
}

/// Deterministic keys for Target (`contract_v2`) snapshots without a source scan.
pub(crate) fn compute_target_keys(
    contract_revision: &str,
) -> Result<(String, String, String), Error> {
    let build_id = build_digest();
    let evidence_key = hash_json(&(CURRENT_STORE_FORMAT, &build_id, "target"))?;
    let decision_key = hash_json(&(
        CURRENT_STORE_FORMAT,
        &build_id,
        &evidence_key,
        contract_revision,
    ))?;
    Ok((evidence_key, decision_key, build_id))
}

/// Compute `evidence_key`, `code_key`, `decision_key`, live Git state, and optional store probes.
pub(crate) fn compute(request: &CheckIdentityRequest) -> Result<CheckIdentityResponse, Error> {
    let mut computed = compute_with_inventory(request)?;
    if let Some(snapshot) = &request.compare_snapshot {
        let files =
            verification_inputs(computed.inventory.entries, computed.verification.as_deref());
        computed.response.changed_inputs =
            archkeel_store::changed_inputs(snapshot, &computed.inventory.canonical_root, &files)
                .map_err(|error| Error::Request(error.to_string()))?
                .map(|changes| ChangedPaths {
                    first_path: changes.first_path,
                    count: changes.count,
                });
    }
    Ok(computed.response)
}

fn build_digest() -> String {
    format!(
        "{}:{}",
        env!("ARCHKEEL_VERSION"),
        env!("ARCHKEEL_CODE_DIGEST")
    )
}

fn window_reviews_env_digest() -> String {
    let gov = std::env::var("ARCHKEEL_GITHUB_GOVERNANCE").ok();
    let pr = std::env::var("ARCHKEEL_GITHUB_PR").ok();
    if gov.is_none() && pr.is_none() {
        return "none".to_owned();
    }
    serde_json::to_vec(&(gov, pr))
        .map(|bytes| sha256_hex(&bytes))
        .unwrap_or_else(|_| "none".to_owned())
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

pub(crate) struct CheckedBase {
    pub(crate) plan: StorePlan,
    pub(crate) path: PathBuf,
    pub(crate) outcome: ProbeOutcome,
}

pub(crate) enum BaseUse<'a> {
    Content,
    Inspect(&'a str),
    VerifyRevision(&'a str),
}

pub(crate) fn probe_base(
    cache_root: &Path,
    repo_hash: &str,
    canonical_root: &str,
    evidence_key: &str,
    decision_key: &str,
    eval_build: &str,
    usage: BaseUse<'_>,
) -> Result<CheckedBase, Error> {
    let check = StoreIdentityCheck {
        canonical_root,
        layer: LayerKind::Base,
        evidence_key,
        secondary_key: decision_key,
        eval_build: Some(eval_build),
    };
    let probe = |name: &str| -> Result<CheckedBase, Error> {
        let (plan, path) = make_layer_plan(cache_root, repo_hash, name);
        let outcome = probe_store(&plan, &check)
            .map_err(|err| Error::Request(format!("store probe failed: {err}")))?;
        Ok(CheckedBase {
            plan,
            path,
            outcome,
        })
    };
    let primary = probe(&format!("{decision_key}.sqlite3"))?;
    let head = match usage {
        BaseUse::Content => return Ok(primary),
        // Code references keep the content handle while a reader leases it.
        BaseUse::Inspect(_) if matches!(primary.outcome, ProbeOutcome::Hit { .. }) => {
            return Ok(primary)
        }
        BaseUse::Inspect(head) | BaseUse::VerifyRevision(head) => head,
    };
    if matches!(&primary.outcome, ProbeOutcome::Hit { built_at_head, .. }
        if built_at_head.as_deref() == Some(head))
    {
        return Ok(primary);
    }
    // A previous evaluation can still be leased. The suffix selects a slot, never proof.
    let suffix = sha256_hex(head.as_bytes());
    let revision = probe(&format!("{decision_key}-{:.32}.sqlite3", suffix))?;
    match &revision.outcome {
        ProbeOutcome::Hit { built_at_head, .. } if built_at_head.as_deref() != Some(head) => Err(
            Error::Request("verification store revision mismatch".to_owned()),
        ),
        ProbeOutcome::Hit { .. } => Ok(revision),
        _ if matches!(usage, BaseUse::VerifyRevision(_))
            && matches!(primary.outcome, ProbeOutcome::Hit { .. }) =>
        {
            Ok(revision)
        }
        _ => Ok(primary),
    }
}

fn probe_layers(
    cache_root: &Path,
    repo_hash: &str,
    inventory: &SourceInventory,
    evidence_key: &str,
    decision_key: &str,
    code_key: &str,
    eval_build: &str,
) -> Result<(Option<StoreProbeReport>, Option<StoreProbeReport>), Error> {
    let base = probe_base(
        cache_root,
        repo_hash,
        &inventory.canonical_root,
        evidence_key,
        decision_key,
        eval_build,
        BaseUse::Inspect(&inventory.git_head),
    )?;
    let (plan, path) = make_code_plan(cache_root, repo_hash, evidence_key, code_key);
    let code = probe_store(
        &plan,
        &StoreIdentityCheck {
            canonical_root: &inventory.canonical_root,
            layer: LayerKind::Code,
            evidence_key,
            secondary_key: code_key,
            eval_build: None,
        },
    )
    .map_err(|err| Error::Request(format!("store probe failed: {err}")))?;
    Ok((
        Some(probe_report(&base.path, base.outcome)),
        Some(probe_report(&path, code)),
    ))
}

fn probe_report(final_path: &Path, outcome: ProbeOutcome) -> StoreProbeReport {
    let path = final_path.to_string_lossy().into_owned();
    match outcome {
        ProbeOutcome::Hit {
            user_version,
            built_at_head,
            built_dirty,
            exit_code: _,
        } => StoreProbeReport {
            status: "hit",
            path,
            user_version: Some(user_version),
            built_at_head,
            built_dirty,
            reason: None,
        },
        ProbeOutcome::Missing => StoreProbeReport {
            status: "missing",
            path,
            user_version: None,
            built_at_head: None,
            built_dirty: None,
            reason: None,
        },
        ProbeOutcome::Incompatible { reason } => StoreProbeReport {
            status: "incompatible",
            path,
            user_version: None,
            built_at_head: None,
            built_dirty: None,
            reason: Some(reason),
        },
    }
}

#[cfg(test)]
#[path = "../tests/unit/store_identity_tests.rs"]
mod tests;
