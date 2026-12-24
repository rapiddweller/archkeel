// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Prepare compiler facts for a Rust scan.

use crate::cargo_metadata::CargoMetadata;
use crate::observations::{no_navigation, Observations, Production};
use crate::refusal::{refused, Refusal};
use crate::repository_root::Root;
use crate::rustc_facts_analysis_cache::{read_index_receipts, VerificationCache};
use crate::{rustc_facts, rustc_facts_cache, rustc_facts_members};
use archkeel_facts::data::{RuntimeSite, RuntimeSiteKind};
use archkeel_facts::envelope::CollectionState;
use archkeel_facts::identity::sha256_hex;
use archkeel_facts::protocol::reply_version;
use archkeel_facts::request::Request;
use archkeel_facts::type_reach::{CompilerReceipts, Config, FactsRefusal, RefusalCause};
use archkeel_rust_collector::WorkspaceMembers;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// AD-1130: the one operator permission to compile the scanned repository. Only the process
/// environment can grant it. No file of the repository can, and the sealed Cargo run does not inherit it.
pub(crate) const ALLOW_BUILD: &str = "ARCHKEEL_ALLOW_BUILD";

/// The typed gap when verification cannot use the compiler.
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

/// Build the embedded compiler driver before a scan and return its source digest.
pub(crate) fn prepare_rustc_facts() -> Result<String, Refusal> {
    let base = facts_cache()?;
    let tools = rustc_facts::FactsTools::system();
    let channel = rustc_facts::channel()
        .ok_or_else(|| refused("type reach", "the driver has no toolchain pin"))?;
    let sha = rustc_facts::sha256();
    rustc_facts::ensure(&tools.rustup, channel, &sha, &base)
        .map_err(|cause| refused("type reach", cause.describe()))?;
    Ok(sha)
}

const NAVIGATION_NOT_REQUESTED: &str = "Rust navigation not requested: \
    calls that need name resolution stay unresolved. \
    Set rust_navigation in the code index request";

pub(crate) struct ScanReceipts {
    directory: Option<PathBuf>,
    pub(crate) receipts: Option<CompilerReceipts>,
    pub(crate) check_refusal: Option<FactsRefusal>,
}

impl ScanReceipts {
    fn refused(reason: FactsRefusal) -> Self {
        Self {
            directory: None,
            receipts: None,
            check_refusal: Some(reason),
        }
    }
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
    cargo: archkeel_facts::cargo::CargoMetadataState,
    receipts: Option<ScanReceipts>,
    members: Option<Result<WorkspaceMembers, String>>,
    single_workspace: bool,
}

/// Analysis scope and operator permission select compiler evidence (AD-4406).
pub(crate) struct RustPlan {
    build: bool,
    navigation: bool,
}

impl RustPlan {
    pub(crate) fn new() -> Self {
        Self {
            build: build_allowed(),
            navigation: false,
        }
    }

    pub(crate) fn code_index(&mut self) {
        self.navigation = true;
    }

    pub(crate) fn disable_rustc_facts(&mut self) {
        self.build = false;
    }

    pub(crate) fn prepare(
        self,
        root: &Root,
        config: &crate::config::Config,
        excluded: &[String],
        receipt: &mut Request,
    ) -> RustInputs {
        let metadata = &mut CargoMetadata::new();
        let roots = &config.roots;
        let exclude_tests = config.exclude_test_sources;
        let cargo = metadata.snapshot_for_roots(root, roots, excluded);
        if let archkeel_facts::request::Resolver::Rust(settings) = &mut receipt.resolver {
            settings.cargo_metadata = cargo.clone();
        }
        let receipts = if self.build {
            Some(
                prepare_compiler_receipts(root, roots, exclude_tests, self.navigation, metadata)
                    .unwrap_or_else(|failure| {
                        ScanReceipts::refused(FactsRefusal::new(
                            RefusalCause::FactsUnreadable,
                            failure.reason,
                        ))
                    }),
            )
        } else {
            // Verification needs an explicit gap. Discovery requested no compiler inventory.
            config.contract.as_ref().map(|_| {
                ScanReceipts::refused(FactsRefusal::new(
                    RefusalCause::OperatorNotAllowed,
                    NOT_ALLOWED,
                ))
            })
        };
        let (members, single_workspace) = match rustc_facts_members::for_scan(
            root.path(),
            roots,
            self.build,
            exclude_tests,
            metadata,
        ) {
            Ok((members, single_workspace)) => (Ok(members), single_workspace),
            Err(reason) => (Err(reason), false),
        };
        RustInputs {
            cargo,
            receipts,
            members: Some(members),
            single_workspace,
        }
    }
}

impl RustInputs {
    #[cfg(test)]
    pub(crate) fn for_test(request: &Request) -> Self {
        let mut inputs = Self::default();
        if let Ok(root) = Root::of(&request.source.root) {
            inputs.cargo =
                CargoMetadata::new().snapshot_for_roots(&root, &request.scope.roots, &[]);
        }
        inputs
    }

    pub(crate) fn collect(mut self, request: Request, explorer: bool) -> Production {
        let version = reply_version(request.protocol_version);
        let mut request = request.rust()?;
        request.resolver.cargo_metadata = self.cargo;
        let verified_analysis = if let Some(receipts) = self
            .receipts
            .as_mut()
            .and_then(|facts| facts.receipts.as_mut())
        {
            let checked = recheck_published(receipts, std::path::Path::new(&request.source.root));
            accept_published(receipts, checked)
        } else {
            Vec::new()
        };
        let facts = self.receipts.as_ref();
        let check_receipts = facts.and_then(|facts| {
            if let Some(refusal) = &facts.check_refusal {
                Some(Err(refusal))
            } else {
                facts
                    .receipts
                    .as_ref()
                    .filter(|receipts| !receipts.runs.is_empty())
                    .map(Ok)
            }
        });
        let production_proven = self.single_workspace
            && check_receipts.and_then(Result::ok).is_some_and(|receipts| {
                receipts.analysis.complete
                    && receipts
                        .runs
                        .iter()
                        .map(|run| &run.config)
                        .eq(verified_analysis.iter().map(|(config, _)| config))
            });
        if !production_proven {
            if let Some(Ok(members)) = &mut self.members {
                members.test_features.clear();
            }
        }
        let (mut reply, navigation) = archkeel_rust_collector::typed_reply(
            &request,
            archkeel_rust_collector::provenance(),
            version,
            check_receipts,
            self.members,
            &verified_analysis,
        )?;
        let navigation = navigation.unwrap_or_else(|| {
            if !request.resolver.code_index {
                return no_navigation(explorer);
            }
            // A missing link of this index must not read as proven absence.
            let coverage = &mut reply.collection_mut().coverage;
            coverage
                .source_call_limitations
                .push(NAVIGATION_NOT_REQUESTED.to_owned());
            CollectionState::NotRequested
        });
        let Some(facts) = facts else {
            return Ok(Observations::new(
                reply,
                CollectionState::NotRequested,
                navigation,
            ));
        };
        let collection = reply.collection_mut();
        let (mut calls, configured) = rustc_facts::read_indirect(
            facts.receipts.as_ref(),
            collection,
            std::path::Path::new(&request.source.root),
            &verified_analysis,
        );
        calls.complete &= self.single_workspace;
        if let Some(written) = collection.written_sites.as_mut() {
            written.complete &= self.single_workspace;
            crate::rustc_facts_windowed::drop_windowed(
                written,
                &collection.evidence,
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
        collection.indirect_calls = Some(calls);
        Ok(Observations::new(reply, windows, navigation))
    }
}

fn prepare_compiler_receipts(
    root: &Root,
    roots: &[String],
    exclude_tests: bool,
    navigation: bool,
    metadata: &mut CargoMetadata,
) -> Result<ScanReceipts, Refusal> {
    let base = facts_cache()?;
    let directory = rustc_facts_cache::receipt_dir(&base)
        .map_err(|why| refused("type reach", format!("cannot reserve receipts: {why}")))?;
    let manifest = roots
        .iter()
        .map(|r| root.path().join(r).join("Cargo.toml"))
        .find(|m| m.is_file())
        .unwrap_or_else(|| root.path().join("Cargo.toml"));
    let produced = rustc_facts::produce_for_scan(
        &rustc_facts::FactsTools::system(),
        root.path(),
        &manifest,
        &base,
        &directory,
        (Some(exclude_tests), navigation),
        metadata,
    );
    let (receipts, failure) = match produced {
        Ok((made, failure)) => (Some(made), failure),
        Err(cause) => (None, Some(cause)),
    };
    Ok(ScanReceipts {
        directory: Some(directory),
        receipts,
        check_refusal: failure.map(|cause| cause.refusal()),
    })
}

pub(crate) struct CheckedAnalysis {
    analysis: (Config, BTreeMap<String, String>),
    stamps: Vec<(PathBuf, u64, SystemTime)>,
}

pub(crate) fn recheck_published(
    receipts: &mut CompilerReceipts,
    root: &Path,
) -> Vec<CheckedAnalysis> {
    let mut verified = Vec::new();
    let mut verification = VerificationCache::default();
    for entry in &mut receipts.analysis.runs {
        let was_complete = entry.complete;
        let index = read_index_receipts(&entry.run.dir.with_extension("index"));
        let mut stamps = Vec::new();
        let units: Option<BTreeMap<_, _>> = if entry.complete
            && !entry.run.units.is_empty()
            && index
                .as_ref()
                .is_some_and(|map| map.len() == entry.run.units.len())
        {
            entry
                .run
                .units
                .iter()
                .map(|unit| {
                    let (text, stamp) = checked_unit(
                        &entry.run.dir,
                        unit,
                        index.as_ref()?,
                        root,
                        &mut verification,
                    )?;
                    stamps.push(stamp);
                    Some((unit.clone(), text))
                })
                .collect()
        } else {
            None
        };
        entry.complete &= units.is_some();
        if let Some(units) = units {
            verified.push(CheckedAnalysis {
                analysis: (entry.run.config.clone(), units),
                stamps,
            });
        }
        if was_complete && !entry.complete {
            eprintln!(
                "rustc facts: {} published receipts or inputs changed or are unreadable",
                entry.run.config.cfg_name()
            );
        }
    }
    verified
}

fn checked_unit(
    dir: &Path,
    unit: &str,
    receipts: &BTreeMap<String, String>,
    root: &Path,
    verification: &mut VerificationCache,
) -> Option<(String, (PathBuf, u64, SystemTime))> {
    let name = format!("{unit}.jsonl");
    let path = dir.join(&name);
    let before = std::fs::metadata(&path).ok()?;
    let stamp = (before.len(), before.modified().ok()?);
    let bytes = std::fs::read(&path).ok()?;
    let after = std::fs::metadata(&path).ok()?;
    if stamp != (after.len(), after.modified().ok()?)
        || receipts.get(&name) != Some(&sha256_hex(&bytes))
    {
        return None;
    }
    let text = String::from_utf8(bytes).ok()?;
    let header = verification.bodies.header(&text)?;
    verification.matching_sources(&header, root)?;
    Some((text, (path, stamp.0, stamp.1)))
}

pub(crate) fn accept_published(
    receipts: &mut CompilerReceipts,
    checked: Vec<CheckedAnalysis>,
) -> Vec<(Config, BTreeMap<String, String>)> {
    checked
        .into_iter()
        .filter_map(|item| {
            let unchanged = item.stamps.iter().all(|(path, length, modified)| {
                std::fs::metadata(path).ok().is_some_and(|metadata| {
                    metadata.len() == *length && metadata.modified().ok().as_ref() == Some(modified)
                })
            });
            if !unchanged {
                if let Some(entry) = receipts
                    .analysis
                    .runs
                    .iter_mut()
                    .find(|entry| entry.run.config == item.analysis.0)
                {
                    entry.complete = false;
                }
                eprintln!("rustc facts: published receipt changed after validation");
                return None;
            }
            Some(item.analysis)
        })
        .collect()
}
