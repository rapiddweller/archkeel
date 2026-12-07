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
#[cfg(test)]
use archkeel_facts::envelope::Profile;
use archkeel_facts::envelope::{EvidenceFacts, Facts, Reply, Source};
use archkeel_facts::request::{Request, Scope};
use archkeel_store::{Ingested, StoreFacts};

pub use crate::producer::check;

/// A typed request planned for the bounded collector and Store path.
pub(crate) struct Prepared<R, S> {
    pub(crate) request: Request<R, S>,
}

pub(crate) trait CollectRequest<S> {
    fn check(&self) -> Result<(), String>;
    fn roots(scope: &S) -> &[String];
    fn scope_matches(requested: &S, scope: &[String]) -> bool;
}

impl CollectRequest<Scope> for Request {
    fn check(&self) -> Result<(), String> {
        self.validate()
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
    fn check(&self) -> Result<(), String> {
        self.validate()
    }

    fn roots(scope: &archkeel_facts::request::SourceScope) -> &[String] {
        &scope.roots
    }

    fn scope_matches(requested: &archkeel_facts::request::SourceScope, scope: &[String]) -> bool {
        scope == requested.roots
    }
}

pub(crate) trait CollectedFacts: archkeel_store::StoreFacts {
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
        clock: Option<&impl Fn() -> Duration>,
        produce: impl FnOnce(Request<R, S>) -> Result<Reply<F>, String> + Send,
        check: impl FnOnce(&F) -> Result<(), String> + Send,
    ) -> Result<(archkeel_store::Ingested<F>, Duration, Duration), Refusal> {
        collect_timed(
            clock,
            move || {
                self.request.check()?;
                let git_head = self.request.snapshot.git_head.clone();
                let dirty = self.request.snapshot.dirty.clone();
                let scope = self.request.scope.clone();
                let reply = produce(self.request)?;
                let source = reply.facts.source();
                if source.git_head != git_head || source.dirty != dirty {
                    return Err("the reply names another snapshot".to_owned());
                }
                if !Request::<R, S>::scope_matches(&scope, &source.scope) {
                    return Err("the reply names another scope".to_owned());
                }
                if reply
                    .facts
                    .scope_paths()
                    .any(|file| !within_scope(Request::<R, S>::roots(&scope), file))
                {
                    return Err("a source path is outside the requested scope".to_owned());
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
            archkeel_snapshot::paths::within(
                &archkeel_snapshot::paths::normpath(root),
                &archkeel_snapshot::paths::normpath(file),
            )
        })
}

/// The Rust syntax walk needs more stack than the default thread stack.
const STACK_BYTES: usize = 256 << 20;

/// The typed reply of the request bytes, validated by the store, or why there is none.
#[cfg(test)]
pub(crate) fn collect(profile: Profile, request: &[u8]) -> Result<Ingested, Refusal> {
    let request: Request =
        serde_json::from_slice(request).map_err(|why| refused("request", why.to_string()))?;
    let root = request.snapshot.root.clone();
    let exclude_tests = request.scope.exclude_test_sources.unwrap_or(false);
    crate::Prepared::new(request)
        .collect(
            None::<&fn() -> Duration>,
            move |request| crate::producer::Ready::default().language(profile, request, false),
            |facts| crate::producer::check_at(facts, Some((&root, exclude_tests))),
        )
        .map(|(ingested, _, _)| ingested)
}

/// The typed reply, and the time of the collector and of the validation of its reply (#659).
pub(crate) fn collect_timed<F: StoreFacts + Send>(
    clock: Option<&impl Fn() -> Duration>,
    produce: impl FnOnce() -> Result<Reply<F>, String> + Send,
    check: impl FnOnce(&F) -> Result<(), String> + Send,
) -> Result<(Ingested<F>, Duration, Duration), Refusal> {
    let started = clock.map(|now| now());
    crate::progress::step();
    let reply = isolated(produce)?.map_err(|why| refused("collector", why))?;
    crate::progress::step();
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
    let ingested = isolated(move || {
        check(&ingested.reply().facts)?;
        Ok::<_, String>(ingested)
    })?
    .map_err(|reason| {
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
    isolated(move || crate::producer::Ready::default().raw(profile, request, false))
        .map_err(|why| why.to_string())?
        .map(|(reply, _, _)| reply)
}

#[cfg(test)]
mod source_port_tests {
    use super::*;
    use archkeel_facts::envelope::EvidenceFacts;
    use archkeel_facts::request::{Request, SourceKind, SourceScope};
    use serde_json::json;

    #[test]
    fn a_typed_source_producer_uses_the_neutral_collection_boundary() {
        let request: Request<SourceKind, SourceScope> = serde_json::from_value(json!({
            "protocol_version": "9.0.0",
            "snapshot": {"root": "/repo", "git_head": "a", "dirty": false},
            "scope": {"roots": ["ops"]},
            "resolver": {"source": "manifest"}
        }))
        .unwrap();
        let reply: Reply<EvidenceFacts> = serde_json::from_value(json!({
            "protocol_version": "15.0.0",
            "provider_sources": [],
            "facts": {
                "source": {"git_head": "a", "dirty": false, "scope": ["ops"], "source_digest": "a".repeat(64)},
                "inputs": [{"path": "ops/deployment.yaml", "digest": "a".repeat(64), "role": "selected"}],
                "coverage": {"selected_files": ["ops/deployment.yaml"], "files_read": 1,
                    "files_parsed": 1, "full_scope": true, "gaps": []},
                "evidence": [{"id": "EVD-file", "file": "ops/deployment.yaml",
                    "line": 1, "end_line": 1, "column": 0, "excerpt": "kind: Deployment"}],
                "sources": [{"id": "FILE-manifest", "kind": {"source": "manifest"},
                    "rel_path": "ops/deployment.yaml", "evidence_id": "EVD-file"}],
                "entities": [{"id": "ENT-deployment", "kind": "deployment",
                    "source_id": "FILE-manifest", "evidence_id": "EVD-file"}]
            }
        }))
        .unwrap();
        reject_other_snapshot_and_scope(&request, &reply);
        check_resolution_evidence(&request, &reply);
        check_store_and_partial_scope(request, reply);
    }

    fn reject_other_snapshot_and_scope(
        request: &Request<SourceKind, SourceScope>,
        reply: &Reply<EvidenceFacts>,
    ) {
        let mut wrong_snapshot = reply.clone();
        wrong_snapshot.facts.source.git_head = "b".to_owned();
        let refusal = crate::Prepared::new(request.clone())
            .collect(
                None::<&fn() -> Duration>,
                move |_| Ok(wrong_snapshot),
                |_| Ok(()),
            )
            .err()
            .expect("a reply for another snapshot must be refused");
        assert_eq!(refusal.part, "collector");
        assert!(refusal.reason.contains("snapshot"));
        let mut alternate_scope = reply.clone();
        alternate_scope.facts.source.scope = vec!["other".to_owned()];
        alternate_scope.facts.inputs[0].path = "other/deployment.yaml".to_owned();
        alternate_scope.facts.coverage.selected_files[0] = "other/deployment.yaml".to_owned();
        alternate_scope.facts.evidence[0].file = "other/deployment.yaml".to_owned();
        alternate_scope.facts.sources[0].rel_path = "other/deployment.yaml".to_owned();
        let refusal = crate::Prepared::new(request.clone())
            .collect(
                None::<&fn() -> Duration>,
                move |_| Ok(alternate_scope),
                |_| Ok(()),
            )
            .err()
            .expect("a reply for another scope must be refused");
        assert!(refusal.reason.contains("scope"));
        for path in [
            "other/deployment.yaml",
            "ops-other/deployment.yaml",
            "ops/../else.yaml",
            "/ops/deployment.yaml",
        ] {
            let mut outside = reply.clone();
            outside.facts.inputs[0].path = path.to_owned();
            outside.facts.coverage.selected_files[0] = path.to_owned();
            outside.facts.evidence[0].file = path.to_owned();
            outside.facts.sources[0].rel_path = path.to_owned();
            let refusal = crate::Prepared::new(request.clone())
                .collect(None::<&fn() -> Duration>, move |_| Ok(outside), |_| Ok(()))
                .err()
                .expect("a selected file outside the requested scope must be refused");
            assert!(refusal.reason.contains("scope"), "{path}: {refusal}");
        }
    }

    fn check_resolution_evidence(
        request: &Request<SourceKind, SourceScope>,
        reply: &Reply<EvidenceFacts>,
    ) {
        let mut outside_evidence = reply.clone();
        let mut input = outside_evidence.facts.inputs[0].clone();
        input.path = "other/secret.yaml".to_owned();
        input.role = archkeel_facts::envelope::Role::Resolution;
        outside_evidence.facts.inputs.push(input);
        let mut site = outside_evidence.facts.evidence[0].clone();
        site.id = archkeel_facts::ids::EvidenceId::new("EVD-secret");
        site.file = "other/secret.yaml".to_owned();
        outside_evidence.facts.evidence.push(site);
        assert!(archkeel_store::ingest_typed(outside_evidence.clone()).is_ok());
        let refusal = crate::Prepared::new(request.clone())
            .collect(
                None::<&fn() -> Duration>,
                move |_| Ok(outside_evidence),
                |_| Ok(()),
            )
            .err()
            .expect("evidence outside the requested scope must be refused");
        assert!(refusal.reason.contains("scope"));
        let mut inside_evidence = reply.clone();
        let mut input = inside_evidence.facts.inputs[0].clone();
        input.path = "ops/other.yaml".to_owned();
        input.role = archkeel_facts::envelope::Role::Resolution;
        inside_evidence.facts.inputs.push(input);
        let mut site = inside_evidence.facts.evidence[0].clone();
        site.id = archkeel_facts::ids::EvidenceId::new("EVD-other");
        site.file = "ops/other.yaml".to_owned();
        inside_evidence.facts.evidence.push(site);
        crate::Prepared::new(request.clone())
            .collect(
                None::<&fn() -> Duration>,
                move |_| Ok(inside_evidence),
                |_| Ok(()),
            )
            .expect("resolution evidence within the scope must remain usable");
    }

    fn check_store_and_partial_scope(
        request: Request<SourceKind, SourceScope>,
        reply: Reply<EvidenceFacts>,
    ) {
        let mut forged = reply.clone();
        forged.facts.entities[0].source_id = archkeel_facts::ids::FactId::new("FILE-absent");
        let refusal = crate::Prepared::new(request.clone())
            .collect(None::<&fn() -> Duration>, move |_| Ok(forged), |_| Ok(()))
            .err()
            .unwrap();
        assert_eq!(refusal.part, "collector");
        assert!(refusal.reason.contains("entity needs an observed source"));
        let (stored, _, _) = crate::Prepared::new(request.clone())
            .collect(None::<&fn() -> Duration>, move |_| Ok(reply), |_| Ok(()))
            .unwrap();
        assert!(stored.linked());
        assert_eq!(stored.reply().facts.sources.len(), 1);
        assert_eq!(
            stored.reply().facts.entities[0].source_id.as_str(),
            "FILE-manifest"
        );
        let mut partial = stored.reply().clone();
        partial
            .facts
            .coverage
            .selected_files
            .push("ops/unread.yaml".to_owned());
        partial.facts.coverage.full_scope = false;
        let mut gap = archkeel_facts::Record::unknown(
            archkeel_facts::ids::FactId::new("UNKNOWN-unread"),
            "unread file",
            None,
            "",
            archkeel_facts::GapFact::collection("unread file", ""),
        );
        if let archkeel_facts::GapFact::CollectionGap(data) = &mut gap.data {
            data.file = Some("ops/unread.yaml".to_owned());
        }
        partial.facts.coverage.gaps.push(gap);
        let (stored_partial, _, _) = crate::Prepared::new(request.clone())
            .collect(None::<&fn() -> Duration>, move |_| Ok(partial), |_| Ok(()))
            .expect("a valid partial scope must remain usable");
        assert!(!stored_partial.reply().facts.coverage.full_scope);
        let mut invalid = request;
        invalid.scope.roots.clear();
        let refusal = crate::Prepared::new(invalid)
            .collect(
                None::<&fn() -> Duration>,
                |_| -> Result<Reply<EvidenceFacts>, String> {
                    Err("invalid request started the producer".to_owned())
                },
                |_| Ok(()),
            )
            .err()
            .unwrap();
        assert_eq!(refusal.part, "collector");
        assert!(refusal
            .reason
            .contains("scope.roots must be a nonempty array"));
    }
}
