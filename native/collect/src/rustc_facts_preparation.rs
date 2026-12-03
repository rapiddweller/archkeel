// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Prepare compiler facts for a Rust scan.

use crate::refusal::{refused, Refusal};
use crate::rustc_facts_command::WorkspaceMetadata;
use crate::{repository, rustc_facts, rustc_facts_cache, rustc_facts_members};
use archkeel_contract::{declared_premise_id, Contract, PremiseName};
use archkeel_facts::data::{RuntimeSite, RuntimeSiteKind};
use archkeel_facts::envelope::{CollectionState, Reply};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::RustRequest;
use archkeel_facts::type_reach::{CompilerReceipts, FactsRefusal, RefusalCause, PREMISE};
use archkeel_rust_collector::WorkspaceMembers;
use std::path::PathBuf;

/// AD-1130: the one operator permission to compile the scanned repository. Only the process
/// environment can grant it. No file of the repository can, and the sealed Cargo run does not inherit it.
pub(crate) const ALLOW_BUILD: &str = "ARCHKEEL_ALLOW_BUILD";

/// The typed gap when the repository asks for compilation and the operator did not allow it.
const NOT_ALLOWED: &str = "type reach not allowed by the operator";

pub(crate) fn build_allowed() -> bool {
    std::env::var_os(ALLOW_BUILD).is_some_and(|value| value == "1")
}

pub(crate) fn facts_cache() -> Result<PathBuf, Refusal> {
    let base = std::env::var_os("ARCHKEEL_FACTS_CACHE")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|home| PathBuf::from(home).join(".cache/archkeel/rustc-facts"))
        })
        .ok_or_else(|| refused("type reach", "no cache directory: set ARCHKEEL_FACTS_CACHE"))?;
    std::fs::create_dir_all(&base)
        .and_then(|()| base.canonicalize())
        .map_err(|why| refused("type reach", format!("cannot open cache: {why}")))
}

pub(crate) struct ScanReceipts {
    directory: Option<PathBuf>,
    pub(crate) receipts: Option<CompilerReceipts>,
    pub(crate) check_refusal: Option<FactsRefusal>,
}

impl Drop for ScanReceipts {
    fn drop(&mut self) {
        if let Some(directory) = &self.directory {
            let _ = std::fs::remove_dir_all(directory);
        }
    }
}

#[derive(Default)]
pub(crate) struct RustInputs {
    receipts: Option<ScanReceipts>,
    members: Option<Result<WorkspaceMembers, String>>,
    legacy: bool,
}

pub(crate) struct RustPlan {
    build: bool,
    legacy: bool,
    premise: bool,
}

impl RustPlan {
    pub(crate) fn new(legacy: bool) -> Self {
        Self {
            build: build_allowed(),
            legacy,
            premise: false,
        }
    }

    pub(crate) fn bind(
        &mut self,
        contract: &Contract,
        requirements: &[String],
    ) -> Result<(), String> {
        if !self.build && !self.legacy && !requirements.is_empty() {
            return Err(format!(
                "Rust door rules need compiler facts, and this run has none: builds are not allowed \
                 or the contract does not declare the premise rust_type_reach. Allow builds \
                 (ARCHKEEL_ALLOW_BUILD=1) and declare the premise, or remove these rules: {}",
                requirements.join(", ")
            ));
        }
        self.premise =
            self.legacy && declared_premise_id(contract, PremiseName::RustTypeReach).is_some();
        Ok(())
    }

    pub(crate) fn prepare(
        self,
        root: &repository::Root,
        roots: &[String],
        exclude_tests: bool,
    ) -> RustInputs {
        let tools = rustc_facts::FactsTools::system();
        let mut metadata = WorkspaceMetadata::new(&tools.rustup, rustc_facts::channel());
        let receipts = (self.legacy || self.build).then(|| {
            prepare_compiler_receipts(root, roots, exclude_tests, &self, &tools, &mut metadata)
                .unwrap_or_else(|failure| ScanReceipts {
                    directory: None,
                    receipts: None,
                    check_refusal: Some(FactsRefusal::new(
                        RefusalCause::FactsUnreadable,
                        failure.reason,
                    )),
                })
        });
        let members = rustc_facts_members::for_scan(root.path(), roots, self.build, &mut metadata);
        RustInputs {
            receipts,
            members: Some(members),
            legacy: self.legacy,
        }
    }
}

impl RustInputs {
    pub(crate) fn collect(
        self,
        request: &RustRequest,
        version: Version,
    ) -> Result<(Reply, CollectionState), String> {
        let facts = self.receipts.as_ref();
        let check_receipts = facts.and_then(|facts| {
            if let Some(refusal) = &facts.check_refusal {
                Some(Err(refusal))
            } else {
                facts.receipts.as_ref().filter(|_| self.legacy).map(Ok)
            }
        });
        let mut reply = archkeel_rust_collector::typed_reply(
            request,
            archkeel_rust_collector::provenance(),
            version,
            check_receipts,
            self.members,
        )?;
        let Some(facts) = facts else {
            return Ok((reply, CollectionState::NotRequested));
        };
        let (mut calls, configured) =
            rustc_facts::read_indirect(facts.receipts.as_ref(), &reply.facts);
        if let Some(written) = reply.facts.written_sites.as_mut() {
            crate::rustc_facts_windowed::drop_windowed(
                written,
                &reply.facts.evidence,
                &calls,
                &configured,
            );
        }
        RuntimeSite::mark_copies(calls.sites.iter_mut().filter_map(|row| {
            Some((
                &row.site,
                RuntimeSiteKind::RustDispatch,
                row.runtime_site.as_mut()?,
            ))
        }));
        let windows = if calls.complete {
            CollectionState::Complete
        } else {
            CollectionState::Partial
        };
        reply.facts.indirect_calls = Some(calls);
        Ok((reply, windows))
    }
}

fn prepare_compiler_receipts(
    root: &repository::Root,
    roots: &[String],
    exclude_tests: bool,
    plan: &RustPlan,
    tools: &rustc_facts::FactsTools,
    metadata: &mut WorkspaceMetadata<'_>,
) -> Result<ScanReceipts, Refusal> {
    let base = facts_cache()?;
    let directory = rustc_facts_cache::receipt_dir(&base)
        .map_err(|why| refused("type reach", format!("cannot reserve receipts: {why}")))?;
    let manifest = roots
        .iter()
        .map(|r| root.path().join(r).join("Cargo.toml"))
        .find(|m| m.is_file())
        .unwrap_or_else(|| root.path().join("Cargo.toml"));
    let missing = plan.legacy && !plan.premise;
    let legacy = plan.premise.then_some(exclude_tests);
    let (receipts, check_refusal) = if plan.build {
        let produced = rustc_facts::produce_for_scan(
            tools,
            root.path(),
            &manifest,
            &base,
            &directory,
            legacy,
            metadata,
        );
        let (receipts, failure) = match produced {
            Ok((made, failure)) => (Some(made), failure),
            Err(cause) => (None, Some(cause)),
        };
        let refusal = missing
            .then(|| {
                FactsRefusal::new(
                    RefusalCause::MissingPremise,
                    format!("the contract does not declare the premise {PREMISE}"),
                )
            })
            .or_else(|| failure.map(|cause| cause.refusal()));
        (receipts, refusal)
    } else {
        (
            None,
            Some(FactsRefusal::new(
                RefusalCause::OperatorNotAllowed,
                NOT_ALLOWED,
            )),
        )
    };
    Ok(ScanReceipts {
        directory: Some(directory),
        receipts,
        check_refusal,
    })
}
