// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The check request of the shell (AD-390). The shell sends `scan` now (AD-406), so this kind is
//! compiled in test builds and with the feature `harness` only (#1095).
//!
//! The shell sends the root contract and its inside contracts, the collector reply, the scan
//! roots and the namespace of the configuration. The request has no producer, pin, profile or
//! standard library field, and `deny_unknown_fields` refuses a request that names one (exit 2).
//! The core uses the pinned names for the runtime key in the reply. An unversioned key
//! permits only names shared by all supported versions.
//!
//! Trust (AD-390 point 2, lead decision L-70): the reply passes through the shell, so its
//! `code_digest` is public text that a caller can write; it is no proof. The core reaches trust
//! only through `stage_one_shell_trust`. That function checks a stale build (the reply of a
//! collector of another build), not a forgery. In stage 1 the trust root is the shell: it
//! starts only the bundled collectors whose files have their recorded digests, and the reference
//! engine decides the same run from the same reply, so a difference is an error. Stage 2 must not
//! start before the core runs the native collectors in its own process (#1095).
//!
//! The request of `archkeel check` also carries the base reply: the reply of the accepted commit
//! (AD-399). The contract of that request is the contract at the baseline commit, which the shell
//! reads from Git. The base reply goes through the same trust function (`scan_trust.rs`).
//!
//! The request then goes through the one engine path of the dual run (`dual_run::run`).

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::contract::RunTree;
use crate::decode::{self, ReplyBytes};
use crate::dual_run::{self, Answered, Run, RunTrust};

/// The protocol of the check request.
/// Version 2 removes `baseline` and adds `base` (AD-399).
/// Version 3 replaces `contract` and `insides` by `contracts`: the node files of a marker-6 tree (path to text).
const PROTOCOL: &str = "archkeel-core-check-3";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckRequest {
    // Checked before through `decode::decode`.
    #[serde(rename = "protocol")]
    _protocol: String,
    contracts: BTreeMap<String, String>,
    reply: Option<ReplyBytes>,
    roots: Vec<String>,
    namespace: String,
    /// The base of `archkeel check`: the reply of the accepted commit; `None` for `report`.
    base: Option<BaseJson>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BaseJson {
    reply: ReplyBytes,
}

/// The frame of one check request. An error is a request that the core cannot read.
pub(crate) fn answer(input: &[u8]) -> Result<Answered, String> {
    let request: CheckRequest = decode::decode(input, PROTOCOL)?;
    let nodes: BTreeMap<String, Vec<u8>> = request
        .contracts
        .into_iter()
        .map(|(path, text)| (path, text.into_bytes()))
        .collect();
    let reply = dual_run::ReplyInput::bytes(
        request
            .reply
            .map(|reply| decode::hex(&reply.hex))
            .transpose()?,
    );
    let base = request
        .base
        .map(|base| decode::hex(&base.reply.hex))
        .transpose()?;
    dual_run::run(
        Run {
            window_reviews: None,
            explorer: false,
            deployment: crate::connectors::Deployment::default(),
            topology: false,
            case: "check".to_owned(),
            path: archkeel_contract::policy::NODE_FILE.to_owned(),
            contract: nodes
                .get(archkeel_contract::policy::NODE_FILE)
                .cloned()
                .ok_or("the node files hold no root node")?,
            tree: RunTree::Supplied(nodes),
            reply,
            sections: Vec::new(),
            namespace: request.namespace,
            roots: request.roots,
            report: false,
            fixed_runtime_load: None,
            trust: RunTrust::ShellCheck { base },
            collect: None,
            documents: None,
            sdk_libraries: Vec::new(),
            scope_hold: None,
            entry_points: None,
            part_id: None,
            others: Vec::new(),
        },
        None,
    )
}

#[cfg(test)]
#[path = "../tests/unit/check_tests.rs"]
mod tests;
