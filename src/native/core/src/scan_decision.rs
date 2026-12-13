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

use serde::Deserialize;

use archkeel_collect::{PhaseClock, Scanned};
use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_facts::data::file_sizes::FileSizeInventory;

use crate::contract::{RunTree, Usable};
use crate::dual_run::{self, Answered, ReplyInput, Run, RunTrust};
use crate::scan_contracts;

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

fn shares_checkout(
    primary: &archkeel_facts::request::Snapshot,
    part: &dual_run::ExtraPart,
    contract_files: &std::collections::BTreeMap<String, String>,
) -> bool {
    let dual_run::Collect::Derived {
        request,
        contract_files: files,
        ..
    } = &part.collect;
    let source = &part.reply.reply().facts.source;
    part.trust.settings.producer() == archkeel_model::Producer::Trusted
        && part.reply.linked()
        && &part.snapshot == primary
        && request.snapshot == part.snapshot
        && source.git_head == part.snapshot.git_head
        && source.dirty == part.snapshot.dirty
        && files == contract_files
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
    clock: Option<&PhaseClock>,
) -> Result<dual_run::EvaluatedScan, crate::refusal::Error> {
    let (part_id, others) = joined.map_or((None, Vec::new()), |(id, others)| (Some(id), others));
    let reading = clock.map(PhaseClock::now);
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
            .collect();
    let window_reviews = if others
        .iter()
        .all(|part| shares_checkout(&scanned.request.snapshot, part, &contract_files))
    {
        crate::github_window_reviews::fetch(&scanned, !others.is_empty())
    } else {
        None
    };
    let mut contract_files = contract_files;
    contract_files.extend(documents.bound());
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
    let read = PhaseClock::elapsed(clock, reading);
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
            trust: RunTrust::Linked {
                collector,
                file_sizes,
            },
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

#[cfg(test)]
#[test]
fn system_reviews_require_the_same_linked_checkout_and_contract_for_each_part() {
    let root = super::tests::repository("review-snapshot");
    let identity = archkeel_collect::Identity {
        root: root.to_str().unwrap(),
        config: "archkeel.toml",
        discover_root: false,
        git_head: None,
        dirty: None,
    };
    let scan = archkeel_collect::LanguagePrepared::prepare(&identity, None, None, false)
        .unwrap()
        .collect(None, false)
        .unwrap();
    let snapshot = scan.request.snapshot.clone();
    let files = std::collections::BTreeMap::from([(".archkeel.json".to_owned(), "a".repeat(64))]);
    let trust = dual_run::linked_trust(
        scan.collector(),
        Arc::default(),
        scan.namespace.clone(),
        Some(&scan.reply),
    );
    let mut part = dual_run::ExtraPart {
        id: "part".to_owned(),
        namespace: scan.namespace,
        trust,
        roots: scan.roots,
        snapshot: snapshot.clone(),
        entry_points: None,
        reply: scan.reply,
        collect: dual_run::Collect::Derived {
            request: scan.request,
            contract_files: files.clone(),
            target: None,
        },
    };
    assert!(shares_checkout(&snapshot, &part, &files));
    assert!(!shares_checkout(&snapshot, &part, &Default::default()));
    let mut other = snapshot.clone();
    other.root.push_str("/other");
    assert!(!shares_checkout(&other, &part, &files));
    let dual_run::Collect::Derived { request, .. } = &mut part.collect;
    request.snapshot.git_head = "b".repeat(40);
    assert!(!shares_checkout(&snapshot, &part, &files));
    let dual_run::Collect::Derived { request, .. } = &mut part.collect;
    request.snapshot = snapshot.clone();
    assert!(shares_checkout(&snapshot, &part, &files));
    part.trust.settings = part
        .trust
        .settings
        .with_producer(archkeel_model::Producer::External);
    assert!(!shares_checkout(&snapshot, &part, &files));
}
