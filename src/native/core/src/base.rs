// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Shell check reply trust (AD-390) and baseline validation (AD-399).
//!
//! `check` decides the rules of the candidate under the contract at the baseline commit, and it
//! reads the accepted commit under the same contract. The rule verdicts of the run do not read the
//! base. So the core takes the base reply only to see it soundly, as the reference engine does
//! before it compares the two commits: the store must accept the reply, the trust function of the
//! request kind (`stage_one_shell_trust`) must trust it, its profile must be the profile of
//! the candidate, and the model of the base must derive under the contract of the request. Each
//! other result holds the base comparison. The candidate rules still use their own evidence.
//! The core takes no verdict of the base from the caller; the request carries only bytes.

use std::collections::BTreeMap;

use archkeel_facts::envelope::validation::library_family;
use archkeel_model::{Producer, Settings};
use archkeel_store::Ingested;

use crate::contract::ContractInput;
use crate::engine::Engine;

use super::frame_parts::CODE_DIGEST;
use super::types::{settings_of, Trust, PRODUCER_NOT_VERIFIED};

/// The first words of each reason of the base. The shell counts them.
const BASE: &str = "the base reply";

/// The candidate inputs that also apply to the base reply.
pub(super) struct Shared {
    pub(super) namespace: String,
    pub(super) input: ContractInput,
    pub(super) nodes: BTreeMap<String, Vec<u8>>,
    pub(super) roots: Vec<String>,
}

/// The reason that the core cannot read the base soundly, or `None`.
pub(super) fn gap(base: &[u8], candidate: Option<&Ingested>, shared: Shared) -> Option<String> {
    read(base, candidate, shared)
        .err()
        .map(|why| format!("{BASE}: {why}"))
}

fn read(base: &[u8], candidate: Option<&Ingested>, shared: Shared) -> Result<(), String> {
    let reply = Engine::validate_reply(base, crate::decode::INFLATE_LIMIT)
        .map_err(|message| format!("the store refuses it: {message}"))?;
    let trust = stage_one_shell_trust(shared.namespace, Some(&reply));
    if let Some(gap) = trust.gap {
        return Err(gap);
    }
    let profile = |reply: &Ingested| reply.reply().facts.profile.as_str();
    same_profile(Some(profile(&reply)), candidate.map(profile))?;
    let settings = settings_of(trust.settings, &shared.input, shared.roots);
    // The base has the contract bytes of the candidate, so the frame already names a contract
    // that the core cannot use; without it, the base has no model.
    Engine::require_model(reply, settings, shared.nodes)
        .map_err(|reason| format!("it gives no model: {reason}"))
}

/// The reference engine compares two commits of one collector only. Without a candidate reply,
/// the frame already names the reply.
fn same_profile(base: Option<&str>, candidate: Option<&str>) -> Result<(), String> {
    match (base, candidate) {
        (Some(base), Some(candidate)) if base != candidate => Err(format!(
            "its profile {base} is not the profile {candidate} of the candidate"
        )),
        _ => Ok(()),
    }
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
#[path = "base_tests.rs"]
mod tests;
