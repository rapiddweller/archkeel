// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Shared scan request protocol types and post-collection decision handoff for single-part and
//! system runs (AD-406, AD-881).
//!
//! Kept as a leaf below `scan` and `scan_parts` so system orchestration never depends back on the
//! top-level scan entry point.

#[cfg(test)]
use std::cell::Cell;
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;

use archkeel_collect::Scanned;
use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_facts::data::file_sizes::FileSizeInventory;
use archkeel_store::Ingested;

use crate::contract::{RunTree, Usable};
use crate::dual_run::{self, Answered, ReplyInput, Run, Shared};
use crate::scan_contracts;

use super::trust_scan::in_process_shared;

/// The byte bound for scan inputs.
pub(super) const MAX_BYTES: u64 = 64 << 20;

#[cfg(test)]
thread_local! {
    pub(super) static COLLECTION_STARTS: Cell<usize> = const { Cell::new(0) };
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ScanRequest {
    #[serde(rename = "protocol")]
    pub(super) _protocol: String,
    pub(super) mode: ScanMode,
    pub(super) root: String,
    /// Repository-relative path to `archkeel.toml`. Omitting or setting `config_optional` lets
    /// the core resolve scan scope from `.archkeel.json` `scan` or deterministic project evidence
    /// when `archkeel.toml` is absent.
    #[serde(default)]
    pub(super) config: Option<String>,
    /// True when the caller did not explicitly request `--config` on the command line.
    #[serde(default)]
    pub(super) config_optional: bool,
    #[serde(default)]
    pub(super) git_head: Option<String>,
    #[serde(default)]
    pub(super) dirty: Option<bool>,
    #[serde(default)]
    pub(super) discover_root: bool,
    #[serde(default)]
    pub(super) topology: bool,
    #[serde(default)]
    pub(super) explorer: bool,
    #[serde(default)]
    pub(super) code_index: bool,
    /// Give the seconds of the phases on standard error (#659). The frame does not change.
    #[serde(default)]
    pub(super) timings: bool,
    /// Verify the whole contract tree: each part collects with its effective configuration, the
    /// parts join into one model, and Eval decides once (D1).
    #[serde(default)]
    pub(super) system: bool,
    /// The document revision that the caller read, for `contract_edit`.
    #[serde(default)]
    pub(super) expected_revision: Option<String>,
    /// The typed edit, for `contract_edit`.
    #[serde(default)]
    pub(super) edit: Option<serde_json::Value>,
}

impl ScanRequest {
    /// Effective configuration path string, defaulting to `archkeel.toml` when omitted or empty.
    pub(super) fn config_path(&self) -> &str {
        match self.config.as_deref() {
            Some(path) if !path.is_empty() => path,
            _ => "archkeel.toml",
        }
    }

    /// True when `archkeel.toml` is optional (either omitted/empty or explicitly marked optional).
    pub(super) fn is_config_optional(&self) -> bool {
        self.config_optional || self.config.as_deref().is_none_or(str::is_empty)
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(untagged)]
pub(super) enum ScanMode {
    Run(dual_run::RunMode),
    Contract(ContractMode),
}

#[derive(Clone, Copy, Deserialize)]
pub(super) enum ContractMode {
    #[serde(rename = "contract_v2")]
    Contract,
    #[serde(rename = "contract")]
    Legacy,
    #[serde(rename = "contract_edit")]
    Edit,
}

/// The run of a scan that `archkeel-collect` completed. `joined` names the primary part of a
/// system run and its further parts; `shared_file_sizes` supplies a pre-measured batch inventory
/// when the system run already measured file sizes once for all parts.
pub(super) fn decide(
    scanned: Scanned,
    contracts: (Usable, u64),
    options: &ScanRequest,
    joined: Option<(String, Vec<dual_run::ExtraPart>)>,
    shared_file_sizes: Option<Arc<FileSizeInventory>>,
    clock: Option<&impl Fn() -> Duration>,
) -> Result<dual_run::EvaluatedScan, crate::refusal::Error> {
    let (part_id, others) = joined.map_or((None, Vec::new()), |(id, others)| (Some(id), others));
    let reading = clock.map(|now| now());
    let (tree, inside_bytes) = contracts;
    // AD-466: the core reads and binds each provenance document of the tree.
    let documents = crate::provenance::read(&scanned, &tree, inside_bytes, MAX_BYTES)?;
    let (path, _) = scanned
        .contract
        .as_ref()
        .ok_or_else(|| crate::refusal::Error::contract("verification requires a contract"))?;
    let contract_files: std::collections::BTreeMap<_, _> =
        std::iter::once((path.clone(), tree.root.digest().as_text().to_owned()))
            .chain(
                tree.node_files
                    .iter()
                    .filter(|(file, _)| file != path)
                    .cloned(),
            )
            .chain(documents.bound())
            .collect();
    let collector = scanned.collector();
    let file_sizes = shared_file_sizes
        .unwrap_or_else(|| Arc::new(scan_contracts::file_sizes(&scanned, &tree, MAX_BYTES)));
    let scope_hold = scanned.test_scope_hold();
    let entry_points = options.explorer.then(|| scanned.entry_points()).flatten();
    let deployment = if options.explorer && part_id.is_some() {
        crate::connectors::read_bindings(&scanned).map_err(crate::refusal::Error::contract)?
    } else {
        crate::connectors::Deployment::default()
    };
    let window_reviews = if others.is_empty() {
        crate::github_window_reviews::fetch(&scanned)
    } else {
        None
    };
    let Scanned {
        roots,
        namespace,
        contract,
        request,
        reply,
        ..
    } = scanned;
    let (path, contract) = contract
        .ok_or_else(|| crate::refusal::Error::contract("verification requires a contract"))?;
    let target = reply.reply().facts.runtime.target_description.clone();
    let library_key = reply.reply().facts.validation.standard_library.clone();
    let sdk_libraries = archkeel_store::sdk_libraries(&library_key)
        .into_iter()
        .map(str::to_owned)
        .collect();
    // End `read` right before `dual_run::evaluate` so provenance, file sizes, and entry points are
    // accounted for in `prepare` with zero overlap against `evaluate`.
    let read = clock
        .zip(reading)
        .map_or(Duration::ZERO, |(now, start)| now().saturating_sub(start));
    let mut evaluated = dual_run::evaluate(
        Run {
            window_reviews,
            case: "scan".to_owned(),
            path,
            contract,
            tree: RunTree::Prepared(Box::new(tree)),
            reply: ReplyInput::Collected(Box::new(Ok(reply))),
            sections: Vec::new(),
            namespace,
            roots,
            report: false,
            fixed_runtime_load: Some(FixedRuntimeLoadRule::Standalone),
            topology: options.topology,
            explorer: options.explorer,
            deployment,
            base: None::<fn(Option<&Ingested>, Shared) -> Option<String>>,
            trust: in_process_shared(collector, file_sizes),
            collect: Some(crate::dual_run::Collect::Derived {
                request,
                contract_files,
                target,
            }),
            documents: Some(documents),
            scope_hold,
            entry_points,
            part_id,
            others,
            sdk_libraries,
        },
        clock,
    )?;
    evaluated.timings.prepare = read;
    Ok(evaluated)
}

pub(super) fn refused(request: &ScanRequest, reason: &str) -> Result<Answered, String> {
    let ScanMode::Run(mode) = request.mode else {
        return Err(reason.to_owned());
    };
    Answered::stopped_scan(
        dual_run::RunStop::Refused {
            reason: reason.to_owned(),
            refusal_kind: dual_run::StopKind::Unsupported,
        },
        mode,
    )
}
