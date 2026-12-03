// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Run the linked collector and validate its typed reply (AD-406).
//!
//! A linked collector takes a validated request on a thread with a large stack. A panic ends that thread: in an
//! unwind build the join gives a refusal with fixed text. In the
//! release build `panic = "abort"` ends the core without a verdict.

use std::time::Duration;

use crate::refusal::{refused, Refusal, RefusalKind};
use crate::rustc_facts_preparation::ScanReceipts;
use archkeel_facts::envelope::{Facts, Profile, Reply};
use archkeel_facts::protocol::reply_version;
use archkeel_facts::request::Request;
use archkeel_facts::type_reach::{CompilerReceipts, FactsRefusal};
use archkeel_rust_collector::WorkspaceMembers;
use archkeel_store::Ingested;

/// The Rust syntax walk needs more stack than the default thread stack.
const STACK_BYTES: usize = 256 << 20;

/// The typed reply of the request bytes, validated by the store, or why there is none.
#[cfg(test)]
pub(crate) fn collect(profile: Profile, request: &[u8]) -> Result<Ingested, Refusal> {
    collect_timed(
        profile,
        serde_json::from_slice(request).map_err(|why| refused("request", why.to_string()))?,
        None::<&fn() -> Duration>,
        false,
        None,
        None,
        false,
    )
    .map(|(ingested, _, _)| ingested)
}

/// The typed reply, and the time of the collector and of the validation of its reply (#659).
pub(crate) fn collect_timed(
    profile: Profile,
    request: Request,
    clock: Option<&impl Fn() -> Duration>,
    explorer: bool,
    facts: Option<&ScanReceipts>,
    members: Option<Result<WorkspaceMembers, String>>,
    legacy_reach: bool,
) -> Result<(Ingested, Duration, Duration), Refusal> {
    let started = clock.map(|now| now());
    let check_receipts = facts.filter(|_| legacy_reach).and_then(|facts| {
        if let Some(refusal) = &facts.check_refusal {
            Some(Err(refusal))
        } else {
            facts.receipts.as_ref().map(Ok)
        }
    });
    crate::progress::step();
    let mut reply =
        isolated(move || linked_reply(profile, request, explorer, check_receipts, members))?
            .map_err(|why| refused("collector", why))?;
    crate::progress::step();
    if profile == Profile::Rust {
        let receipts = facts.and_then(|facts| facts.receipts.as_ref());
        let (calls, configured) = crate::rustc_facts::read_indirect(receipts, &reply.facts);
        if let Some(written) = reply.facts.written_sites.as_mut() {
            crate::rustc_facts_windowed::drop_windowed(
                written,
                &reply.facts.evidence,
                &calls,
                &configured,
            );
        }
        reply.facts.indirect_calls = Some(calls);
    }
    let collected = clock
        .zip(started)
        .map_or(Duration::ZERO, |(now, start)| now() - start);
    let validating = clock.map(|now| now());
    let ingested = archkeel_store::ingest_typed(reply).map_err(|reason| {
        refused(
            "collector",
            format!("the store refuses the reply of the collector: {reason}"),
        )
    })?;
    check(&ingested.reply().facts).map_err(|reason| {
        refused(
            "collector",
            format!("the store refuses the reply of the collector: {reason}"),
        )
    })?;
    Ok((
        ingested,
        collected,
        clock
            .zip(validating)
            .map_or(Duration::ZERO, |(now, start)| now() - start),
    ))
}

/// The checks that only the collector of the profile of a reply knows (AD-688). They run after
/// the store has validated the reply with its language-free minimum and the validation block, so
/// they only add rules. The TypeScript and the Rust collector state every rule in their block.
pub fn check(facts: &Facts) -> Result<(), String> {
    match facts.profile {
        Profile::Python => archkeel_python_collector::check(facts),
        Profile::Dart => archkeel_dart_collector::check(facts),
        Profile::TypeScript | Profile::Rust => Ok(()),
    }
}

/// Run `work` on its own thread. A panic is a named error of an unwind build; see the module text
/// for the release build.
pub(crate) fn isolated<T: Send>(work: impl FnOnce() -> T + Send) -> Result<T, Refusal> {
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("archkeel-collect".to_owned())
            .stack_size(STACK_BYTES)
            .spawn_scoped(scope, move || archkeel_snapshot::work::bounded(work))
            .map_err(|error| {
                refused(
                    "collector",
                    format!("cannot start the collector thread: {error}"),
                )
            })?;
        handle
            .join()
            .map_err(|_| refused("collector", "the collector stopped with a panic"))?
            .map_err(|limit| Refusal {
                part: "parse work",
                reason: limit.to_string(),
                kind: RefusalKind::ParseWork,
            })
    })
}

/// The typed reply without the store, for the comparison with the bytes of the binary.
#[cfg(test)]
pub(crate) fn reply_of(profile: Profile, request: &[u8]) -> Result<Reply, String> {
    let request = serde_json::from_slice(request).map_err(|why| why.to_string())?;
    isolated(move || linked_reply(profile, request, false, None, None))
        .map_err(|why| why.to_string())?
}

fn linked_reply(
    profile: Profile,
    request: Request,
    explorer: bool,
    receipts: Option<Result<&CompilerReceipts, &FactsRefusal>>,
    members: Option<Result<WorkspaceMembers, String>>,
) -> Result<Reply, String> {
    request.validate()?;
    let version = reply_version(request.protocol_version);
    match profile {
        Profile::Python => {
            let request = request.python()?;
            let build = &archkeel_python_collector::BUILD;
            if explorer {
                archkeel_python_collector::typed_reply_with_navigation(&request, build, true)
            } else {
                archkeel_python_collector::typed_reply(&request, build)
            }
        }
        Profile::Dart => {
            let request = request.dart()?;
            archkeel_dart_collector::typed_reply(
                &request,
                archkeel_dart_collector::provenance(),
                version,
            )
        }
        Profile::Rust => archkeel_rust_collector::typed_reply(
            &request.rust()?,
            archkeel_rust_collector::provenance(),
            version,
            receipts,
            members,
        ),
        Profile::TypeScript => archkeel_typescript_collector::typed_reply(
            &request.typescript()?,
            archkeel_typescript_collector::provenance(),
            version,
        ),
    }
}
