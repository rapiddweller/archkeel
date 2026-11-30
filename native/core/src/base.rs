// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The base of a check request (AD-399): the reply of the accepted commit of `archkeel check`.
//!
//! `check` decides the rules of the candidate under the contract at the baseline commit, and it
//! reads the accepted commit under the same contract. The rule verdicts of the run do not read the
//! base. So the core takes the base reply only to see it soundly, as the reference engine does
//! before it compares the two commits: the store must accept the reply, the trust function of the
//! request kind (`check::stage_one_shell_trust`) must trust it, its profile must be the profile of
//! the candidate, and the model of the base must derive under the contract of the request. Each
//! other result is one reason that names the whole contract, so the frame never decides the run.
//! The core takes no verdict of the base from the caller; the request carries only bytes.

use archkeel_store::Ingested;

use crate::dual_run::{self, Shared, Trust};
use crate::engine::{Answer, Engine};
use crate::ingest::ReplyState;
use crate::request::Request;

/// The first words of each reason of the base. The shell counts them.
const BASE: &str = "the base reply";

/// The base reply of a check request and the trust function of its request kind.
pub(crate) struct Base<T> {
    pub(crate) reply: Vec<u8>,
    pub(crate) trust: T,
}

/// The reason that the core cannot read the base soundly, or `None`.
pub(crate) fn gap(
    base: Base<impl FnOnce(String, Option<&Ingested>) -> Trust>,
    candidate: Option<&Ingested>,
    shared: Shared,
) -> Option<String> {
    read(base, candidate, shared)
        .err()
        .map(|why| format!("{BASE}: {why}"))
}

fn read(
    base: Base<impl FnOnce(String, Option<&Ingested>) -> Trust>,
    candidate: Option<&Ingested>,
    shared: Shared,
) -> Result<(), String> {
    let mut engine = Engine::default();
    match engine.answer(Request::Ingest {
        reply: base.reply,
        inflate_limit: crate::decode::INFLATE_LIMIT,
    }) {
        Answer::Reply(ReplyState::Ingested(_)) => {}
        Answer::Reply(ReplyState::Refused(message)) => {
            return Err(format!("the store refuses it: {message}"));
        }
        other => return Err(format!("unexpected answer {other:?}")),
    }
    let trust = (base.trust)(shared.namespace, engine.reply());
    if let Some(gap) = trust.gap {
        return Err(gap);
    }
    let profile = |reply: &Ingested| reply.reply().facts.profile.as_str();
    same_profile(engine.reply().map(profile), candidate.map(profile))?;
    let settings = dual_run::settings_of(trust.settings, &shared.input, shared.roots);
    engine.answer(Request::Settings(settings));
    // The base has the contract bytes of the candidate, so the frame already names a contract
    // that the core cannot use; without it, the base has no model.
    engine.answer(Request::Contract(shared.input));
    let (_, derived) = engine.derived();
    derived
        .models()
        .map(|_| ())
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
#[path = "base_tests.rs"]
mod tests;
