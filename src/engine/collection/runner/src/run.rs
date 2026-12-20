// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Run the linked collector and validate its typed reply (AD-406).
//!
//! A linked collector takes a validated request on a thread with a large stack. A panic ends that thread: in an
//! unwind build the join gives a refusal with fixed text. In the
//! release build `panic = "abort"` ends the core without a verdict.

use std::time::Duration;

use crate::observations::ClaimFailure;
use crate::phase_clock::PhaseClock;
use crate::refusal::{refused, Refusal, RefusalKind};
use archkeel_admission::{AdmittedFacts, Ingested};
#[cfg(test)]
use archkeel_facts::envelope::Profile;
use archkeel_facts::envelope::{EvidenceFacts, Facts, Reply, Source};
use archkeel_facts::request::{Request, Scope};

pub use crate::producers::check;

/// A typed request planned for the bounded collector and Admission path.
pub(crate) struct Prepared<R, S> {
    pub(crate) request: Request<R, S>,
}

pub(crate) trait CollectRequest<S> {
    fn check(&self) -> Result<(), Refusal>;
    fn roots(scope: &S) -> &[String];
    fn scope_matches(requested: &S, scope: &[String]) -> bool;
}

impl CollectRequest<Scope> for Request {
    fn check(&self) -> Result<(), Refusal> {
        self.validate().map_err(|why| refused("collector", why))
    }

    fn roots(scope: &Scope) -> &[String] {
        &scope.roots
    }

    fn scope_matches(requested: &Scope, scope: &[String]) -> bool {
        Scope::matches_labels(&requested.roots, scope)
    }
}

impl CollectRequest<archkeel_facts::request::SourceScope>
    for Request<archkeel_facts::request::SourceKind, archkeel_facts::request::SourceScope>
{
    fn check(&self) -> Result<(), Refusal> {
        self.validate().map_err(|why| refused("collector", why))
    }

    fn roots(scope: &archkeel_facts::request::SourceScope) -> &[String] {
        &scope.roots
    }

    fn scope_matches(requested: &archkeel_facts::request::SourceScope, scope: &[String]) -> bool {
        scope == requested.roots
    }
}

pub(crate) trait CollectedFacts: archkeel_admission::AdmittedFacts {
    fn source(&self) -> &Source;
    fn scope_paths(&self) -> impl Iterator<Item = &str>;
}

impl CollectedFacts for Facts {
    fn source(&self) -> &Source {
        &self.source
    }

    fn scope_paths(&self) -> impl Iterator<Item = &str> {
        self.coverage.selected_files.iter().map(String::as_str)
    }
}

impl CollectedFacts for EvidenceFacts {
    fn source(&self) -> &Source {
        &self.source
    }

    fn scope_paths(&self) -> impl Iterator<Item = &str> {
        self.coverage
            .selected_files
            .iter()
            .map(String::as_str)
            .chain(self.inputs.iter().map(|input| input.path.as_str()))
            .chain(self.evidence.iter().map(|site| site.file.as_str()))
    }
}

impl<R: Send, S: Clone + Send> Prepared<R, S>
where
    Request<R, S>: CollectRequest<S>,
{
    pub(crate) fn new(request: Request<R, S>) -> Self {
        Self { request }
    }

    pub(crate) fn collect<F: CollectedFacts + Send>(
        self,
        clock: Option<&PhaseClock>,
        produce: impl FnOnce(Request<R, S>) -> Result<Reply<F>, Refusal> + Send,
        check: impl FnOnce(&F) -> Result<(), ClaimFailure> + Send,
    ) -> Result<(archkeel_admission::Ingested<F>, Duration, Duration), Refusal> {
        collect_timed(
            clock,
            move || {
                self.request.check()?;
                let git_head = self.request.source.git_head.clone();
                let dirty = self.request.source.dirty.clone();
                let scope = self.request.scope.clone();
                let reply = produce(self.request)?;
                let source = reply.observations().source();
                if source.git_head != git_head || source.dirty != dirty {
                    return Err(refused("collector", "the reply names another snapshot"));
                }
                if !Request::<R, S>::scope_matches(&scope, &source.scope) {
                    return Err(refused("collector", "the reply names another scope"));
                }
                if reply
                    .observations()
                    .scope_paths()
                    .any(|file| !within_scope(Request::<R, S>::roots(&scope), file))
                {
                    return Err(refused(
                        "collector",
                        "a source path is outside the requested scope",
                    ));
                }
                Ok(reply)
            },
            check,
        )
    }
}

fn within_scope(roots: &[String], file: &str) -> bool {
    archkeel_facts::identity::inside(file)
        && roots.iter().any(|root| {
            archkeel_source::paths::within(
                &archkeel_source::paths::normpath(root),
                &archkeel_source::paths::normpath(file),
            )
        })
}

/// The Rust syntax walk needs more stack than the default thread stack.
const STACK_BYTES: usize = 256 << 20;

#[cfg(test)]
fn decode_request(request: &[u8]) -> Result<Request, serde_json::Error> {
    let mut request: Request = serde_json::from_slice(request)?;
    if let archkeel_facts::request::Resolver::Rust(ref mut settings) = request.resolver {
        if let Ok(repo_root) = crate::repository::Root::of(&request.source.root) {
            let mut cargo = crate::cargo_metadata::CargoMetadata::new();
            settings.cargo_metadata =
                cargo.snapshot_for_roots(&repo_root, &request.scope.roots, &[]);
        }
    }
    Ok(request)
}

/// The typed reply of the request bytes, validated by Admission, or why there is none.
#[cfg(test)]
pub(crate) fn collect(profile: Profile, request: &[u8]) -> Result<Ingested, Refusal> {
    let request = decode_request(request).map_err(|why| refused("request", why.to_string()))?;
    let root = request.source.root.clone();
    let exclude_tests = request.scope.exclude_test_sources.unwrap_or(false);
    Prepared::new(request)
        .collect(
            None,
            move |request| {
                crate::producers::Ready::unprepared(profile)
                    .collect(profile, request, false)
                    .map_err(|why| refused("collector", why.to_string()))
            },
            |facts| {
                crate::producers::check_at(
                    facts,
                    Some(crate::producers::Scan {
                        root: &root,
                        exclude_tests,
                        code_index: false,
                    }),
                )
            },
        )
        .map(|(ingested, _, _)| ingested)
}

/// The typed reply, and the time of the collector and of the validation of its reply (#659).
pub(crate) fn collect_timed<F: AdmittedFacts + Send>(
    clock: Option<&PhaseClock>,
    produce: impl FnOnce() -> Result<Reply<F>, Refusal> + Send,
    check: impl FnOnce(&F) -> Result<(), ClaimFailure> + Send,
) -> Result<(Ingested<F>, Duration, Duration), Refusal> {
    let started = clock.map(PhaseClock::now);
    crate::progress::step();
    let reply = isolated(produce)??;
    crate::progress::step();
    let collected = PhaseClock::elapsed(clock, started);
    let validating = clock.map(PhaseClock::now);
    let refusal = |reason: String| {
        refused(
            "collector",
            format!("admission refuses the reply of the collector: {reason}"),
        )
    };
    let ingested = archkeel_admission::ingest_typed(reply).map_err(refusal)?;
    let ingested = isolated(move || {
        check(ingested.facts())?;
        Ok::<_, ClaimFailure>(ingested)
    })?
    .map_err(|failure| refusal(failure.to_string()))?;
    Ok((ingested, collected, PhaseClock::elapsed(clock, validating)))
}

/// Run `work` on its own thread. A panic is a named error of an unwind build; see the module text
/// for the release build.
pub(crate) fn isolated<T: Send>(work: impl FnOnce() -> T + Send) -> Result<T, Refusal> {
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("archkeel-runner".to_owned())
            .stack_size(STACK_BYTES)
            .spawn_scoped(scope, move || archkeel_source::work::bounded(work))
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

/// The typed reply without Admission, for the comparison with the bytes of the binary.
#[cfg(test)]
pub(crate) fn reply_of(profile: Profile, request: &[u8]) -> Result<Reply, String> {
    let request = decode_request(request).map_err(|why| why.to_string())?;
    isolated(move || crate::producers::Ready::unprepared(profile).raw(profile, request, false))
        .map_err(|why| why.to_string())?
        .map(|observations| observations.reply)
        .map_err(|why| why.to_string())
}

#[cfg(test)]
#[path = "../tests/unit/run_source_port_tests.rs"]
mod source_port_tests;
