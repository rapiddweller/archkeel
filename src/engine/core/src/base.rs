// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Shell check reply trust (AD-390) and baseline validation (AD-399).
//!
//! `check` decides the rules of the candidate under the contract at the baseline commit, and it
//! reads the accepted commit under the same contract. The rule verdicts of the run do not read the
//! base. So the core takes the base reply only to see it soundly, as the reference engine does
//! before it compares the two commits: admission must accept the reply, the trust function of the
//! request kind (`stage_one_shell_trust`) must trust it, its profile must be the profile of
//! the candidate, and the model of the base must derive under the contract of the request. Each
//! other result holds the base comparison. The candidate rules still use their own evidence.
//! The core takes no verdict of the base from the caller; the request carries only bytes.

use std::collections::BTreeMap;

use archkeel_admission::Ingested;

use crate::contract::ContractInput;
use crate::engine::Engine;

use super::scan_trust::stage_one_shell_trust;
use super::types::settings_of;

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
        .map_err(|message| format!("admission refuses it: {message}"))?;
    let trust = stage_one_shell_trust(shared.namespace, Some(&reply));
    if let Some(gap) = trust.gap {
        return Err(gap);
    }
    let profile = |reply: &Ingested| reply.facts().profile.as_str();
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

#[cfg(test)]
#[path = "../tests/unit/base_tests.rs"]
mod tests;
