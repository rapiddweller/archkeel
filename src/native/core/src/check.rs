// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The check request of the shell (AD-390). The shell sends `scan` now (AD-406), so this kind is
//! compiled in test builds and with the feature `harness` only (#1095).
//!
//! The shell sends the root contract and its inside contracts, the collector reply, the scan
//! roots and the namespace of the configuration. The request has no producer, pin, profile or
//! standard library field, and `deny_unknown_fields` refuses a request that names one (exit 2).
//! The core reads the profile from the reply and takes the pinned standard library of that
//! profile.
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
//! reads from Git. The base reply goes through the same trust function (`base.rs`).
//!
//! The request then goes through the one engine path of the dual run (`dual_run::run`).

use std::collections::BTreeMap;

use serde::Deserialize;

use archkeel_facts::envelope::validation::library_family;
use archkeel_model::{Producer, Settings};
use archkeel_store::Ingested;

use crate::base::Base;
use crate::contract::RunTree;
use crate::decode::{self, ReplyBytes};
use crate::dual_run::CODE_DIGEST;
use crate::dual_run::{self, Answered, Run, Trust};
use crate::scan::PRODUCER_NOT_VERIFIED;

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
        .transpose()?
        .map(|reply| {
            let base = Base {
                reply,
                trust: stage_one_shell_trust,
            };
            move |candidate: Option<&Ingested>, shared| crate::base::gap(base, candidate, shared)
        });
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
            base,
            trust: stage_one_shell_trust,
            collect: None,
            documents: None,
            sdk_libraries: Vec::new(),
            scope_hold: None,
            entry_points: None,
            part_id: None,
            others: Vec::new(),
        },
        None::<&fn() -> std::time::Duration>,
    )
}

/// Stage 1 trust of the shell-run bundled collector. Limit (AD-390): the shell is the trust
/// root; the digest check catches a stale build, not a forged reply.
///
/// It gives the settings of the profile of the reply. It trusts the producer only when the reply
/// names the collector of its own profile and the code digest of this core build. Any other reply
/// (another adapter, another or an empty digest) names the whole contract with
/// `PRODUCER_NOT_VERIFIED` (exit 3). Without a valid reply the frame already names the reply.
/// This is the only place where the check request reaches `Producer::Trusted`, for the reply and
/// for the base reply.
pub(crate) fn stage_one_shell_trust(namespace: String, reply: Option<&Ingested>) -> Trust {
    let Some(reply) = reply else {
        return Trust {
            settings: Settings::new(namespace, String::new(), Vec::new()),
            gap: None,
        };
    };
    let facts = &reply.reply().facts;
    let profile = facts.profile;
    let standard_library = archkeel_store::standard_library(&facts.validation.standard_library)
        .into_iter()
        .map(str::to_owned)
        .collect();
    let settings = Settings::new(namespace, profile.as_str().to_owned(), standard_library);
    let adapter = &facts.adapter;
    // AD-688: the standard library key of a trusted reply names the list of its adapter.
    let own_list = library_family(&facts.validation.standard_library) == adapter.name;
    if adapter.name == profile.as_str() && adapter.code_digest == CODE_DIGEST && own_list {
        return Trust {
            settings: settings.with_producer(Producer::Trusted),
            gap: None,
        };
    }
    Trust {
        settings,
        gap: Some(format!(
            "{PRODUCER_NOT_VERIFIED}: the reply names the adapter {} with the code digest {}, \
             and this core build has the code digest {}",
            adapter.name, adapter.code_digest, CODE_DIGEST
        )),
    }
}

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;
