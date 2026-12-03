// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Run the linked collector and validate its typed reply (AD-406).
//!
//! A linked collector takes a validated request on a thread with a large stack. A panic ends that thread: in an
//! unwind build the join gives a refusal with fixed text. In the
//! release build `panic = "abort"` ends the core without a verdict.

use std::{collections::BTreeMap, time::Duration};

use crate::refusal::{refused, Refusal, RefusalKind};
use crate::rustc_facts_preparation::RustInputs;
use archkeel_facts::data::{RuntimeSite, RuntimeSiteKind};
use archkeel_facts::envelope::{CollectionState, Facts, Profile, Reply, ScopeStates};
use archkeel_facts::page_load::PageLoadTarget;
use archkeel_facts::protocol::reply_version;
use archkeel_facts::request::Request;
use archkeel_facts::{GapFact, Section};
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
    )
    .map(|(ingested, _, _)| ingested)
}

/// The typed reply, and the time of the collector and of the validation of its reply (#659).
pub(crate) fn collect_timed(
    profile: Profile,
    request: Request,
    clock: Option<&impl Fn() -> Duration>,
    explorer: bool,
    rust: Option<RustInputs>,
) -> Result<(Ingested, Duration, Duration), Refusal> {
    let started = clock.map(|now| now());
    crate::progress::step();
    let mut reply = isolated(move || linked_reply(profile, request, explorer, rust))?
        .map_err(|why| refused("collector", why))?;
    crate::progress::step();
    let incomplete_windows = mark_ambiguity(&mut reply.facts);
    let facts = &mut reply.facts;
    let source = if facts.coverage.full_scope {
        CollectionState::Complete
    } else {
        CollectionState::Partial
    };
    let files_parsed = usize::try_from(facts.coverage.files_parsed).ok();
    let unread_source = files_parsed != Some(facts.coverage.selected_files.len())
        || facts.coverage.files_read != facts.coverage.files_parsed;
    let windows = match &facts.indirect_calls {
        None if profile == Profile::Rust => CollectionState::NotRequested,
        _ if incomplete_windows || unread_source => CollectionState::Partial,
        Some(inventory) if !inventory.complete => CollectionState::Partial,
        _ => CollectionState::Complete,
    };
    let source_calls = match (explorer, profile) {
        (false, _) => CollectionState::NotRequested,
        (true, Profile::Python) => source,
        (true, _) => CollectionState::Unsupported,
    };
    facts.coverage.scope_states = Some(ScopeStates {
        source,
        windows,
        source_calls,
    });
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

fn mark_ambiguity(facts: &mut Facts) -> bool {
    let gaps = facts
        .coverage
        .gaps
        .iter_mut()
        .chain(facts.sections.iter_mut().flat_map(|section| match section {
            Section::Unknowns(gaps) => gaps.as_mut_slice(),
            _ => &mut [],
        }));
    let mut incomplete = false;
    mark_copies(gaps.filter_map(|gap| {
        let data = match &mut gap.data {
            GapFact::CollectionGap(data)
            | GapFact::SourceResolutionGap(data)
            | GapFact::DynamicImportLimit(data)
            | GapFact::PrivateAttributeAccessLimit(data)
            | GapFact::ExceptionGap { data, .. } => data,
        };
        incomplete |= data.window_inventory_incomplete;
        Some((
            gap.id.as_str(),
            data.runtime_site_kind?,
            data.runtime_site.as_mut()?,
        ))
    }));
    let page_writes = facts.page_loads.iter_mut().flatten().flat_map(|load| {
        let writes = match &mut load.target {
            PageLoadTarget::File { outside_writes, .. } => outside_writes.as_mut_slice(),
            PageLoadTarget::Inline { writes } => writes.as_mut_slice(),
            PageLoadTarget::Unresolved(_) => {
                incomplete = true;
                &mut []
            }
        };
        incomplete |= writes.iter().any(|write| write.site.is_none());
        writes
    });
    mark_copies(page_writes.filter_map(|write| {
        Some((
            write.id.as_str(),
            RuntimeSiteKind::TypescriptOutsideScript,
            write.site.as_mut()?,
        ))
    }));
    if let Some(inventory) = &mut facts.indirect_calls {
        mark_copies(inventory.sites.iter_mut().filter_map(|row| {
            Some((
                &row.site,
                RuntimeSiteKind::RustDispatch,
                row.runtime_site.as_mut()?,
            ))
        }));
    }
    incomplete
}

fn mark_copies<'a, Id: Copy + PartialEq>(
    sites: impl Iterator<Item = (Id, RuntimeSiteKind, &'a mut RuntimeSite)>,
) {
    let mut anchors = BTreeMap::new();
    let mut observed = Vec::new();
    for (id, kind, site) in sites {
        let key = (
            kind,
            site.path.clone(),
            site.caller.clone(),
            site.witness.anchor().to_owned(),
        );
        let first = anchors.entry(key.clone()).or_insert(Some(id));
        if first.is_some_and(|first| first != id) {
            *first = None;
        }
        observed.push((key, site));
    }
    for (key, site) in observed {
        site.ambiguous = anchors.get(&key).is_some_and(Option::is_none);
    }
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
    isolated(move || linked_reply(profile, request, false, None)).map_err(|why| why.to_string())?
}

fn linked_reply(
    profile: Profile,
    request: Request,
    explorer: bool,
    rust: Option<RustInputs>,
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
        Profile::Rust => rust.unwrap_or_default().collect(&request.rust()?, version),
        Profile::TypeScript => archkeel_typescript_collector::typed_reply(
            &request.typescript()?,
            archkeel_typescript_collector::provenance(),
            version,
        ),
    }
}
