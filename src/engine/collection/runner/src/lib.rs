// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! archkeel-runner: the composition between the core and the collectors (AD-406, #1095).
//!
//! It is the only crate that names a language. The core gives it the scan identity: the
//! repository root, the location of the configuration, and the Git head and dirty state that the
//! shell read. It reads the configuration itself, derives the profile, the scan roots, the
//! namespace, the test scope and the resolver settings. It runs the collector for that profile.
//! It gives Admission the typed reply and returns the validated
//! reply and the contract bytes, or a `Refusal` that names the part it cannot run. No plugin, no
//! trait: one function selects the collector.
//!
//! Trust: the core trusts the reply because it ran the collector itself; no digest and no reply
//! bytes come from the caller. The caller still chooses the root and the configuration file, and
//! the shell still gives the dirty state as provenance (AD-406 names what stage 2 needs).

#![forbid(unsafe_code)]
#![deny(unreachable_pub)]

mod config;
mod config_resolve;
mod config_scope;
mod dart;
mod discovery;
pub use discovery::{DiscoveryPlan, DiscoveryResult};
mod entry_points;
mod facts_lock;
mod file_sizes;
mod git;
mod identity;
mod implicit_scope;
pub mod migration;
mod outside_reach;
mod phase_clock;
#[cfg(feature = "test-prep-count")]
mod prep_counter;
mod producer;
mod progress;
mod project_detect;
mod python;
mod refusal;
mod repository;
#[cfg(not(unix))]
mod repository_directory;
#[cfg(unix)]
mod repository_directory_unix;
mod repository_root;
mod run;
pub mod rust_navigation;
mod rustc_facts;
mod rustc_facts_analysis_cache;
mod rustc_facts_cache;
mod rustc_facts_command;
mod rustc_facts_job;
mod rustc_facts_members;
mod rustc_facts_preparation;
mod rustc_facts_records;
mod rustc_facts_windowed;
mod scanned;

use std::collections::BTreeSet;
use std::time::Duration;

use archkeel_admission::Ingested;
#[cfg(test)]
use archkeel_facts::envelope::Dirty;
use archkeel_facts::envelope::Profile;
#[cfg(test)]
use archkeel_facts::request::Request;
use archkeel_facts::request::{Resolver, Scope, SourceInput};

use crate::config_resolve::{language, request, ResolveError, TomlSource};
use crate::config_scope::DeclaredScan;
pub use crate::identity::Identity;
pub use crate::phase_clock::PhaseClock;
pub use crate::progress::steps;
use crate::refusal::refused;
pub use crate::refusal::{ProjectFailure, Refusal, RefusalKind};
pub use crate::repository::{ContractDirectories, ContractFiles, DirectoryReadError, Over};
pub use crate::run::check;
#[cfg(test)]
pub(crate) use crate::run::reply_of;
pub(crate) use crate::run::Prepared;
use crate::rustc_facts_preparation::facts_cache;
#[cfg(test)]
pub(crate) use crate::rustc_facts_preparation::ALLOW_BUILD;
pub use crate::scanned::Scanned;

use crate::producer::{built, test_features};

/// Build the embedded compiler driver before a scan and return its source digest.
pub fn prepare_rustc_facts() -> Result<String, Refusal> {
    let base = facts_cache()?;
    let tools = rustc_facts::FactsTools::system();
    let channel = rustc_facts::channel()
        .ok_or_else(|| refused("type reach", "the driver has no toolchain pin"))?;
    let sha = rustc_facts::sha256();
    rustc_facts::ensure(&tools.rustup, channel, &sha, &base)
        .map_err(|cause| refused("type reach", cause.describe()))?;
    Ok(sha)
}

impl ContractFiles {
    /// Prepare repository-level state (`git::head`, `repository::survey`, `git::dirty`) once on an
    /// already-opened `ContractDirectories` handle so every part of a run shares one verified
    /// `(Root, SourceInput)` and one root contract byte buffer.
    pub fn prepare_repository(
        directories: &ContractDirectories,
        identity: &Identity<'_>,
        root_contract: (String, Vec<u8>),
    ) -> Result<Self, Refusal> {
        built(test_features())?;
        let root = directories.root().clone();
        let source_input = repository::verify_source_input(&root, identity)?;
        Ok(Self::from_verified(root, root_contract, Some(source_input)))
    }
}

/// The configuration and contract read before the collector runs.
pub struct LanguagePrepared {
    config: config::Config,
    /// The root contract and the reader for its mounts.
    pub contract: Option<ContractFiles>,
    /// The selected collector profile.
    pub language: archkeel_facts::language::Language,
    producer: producer::Plan,
    root: repository::Root,
    request: Prepared<Resolver, Scope>,
    implicit: bool,
    prepared: Duration,
}

/// An input failure or a rejected configuration that can still name a contract.
#[derive(Debug)]
pub enum PrepareError {
    /// Preparation has no usable inputs.
    Input(Refusal),
    /// The configuration cannot run, independently of collection evidence.
    Configuration {
        /// The reason that the configuration cannot run.
        refusal: Refusal,
        /// The safely named contract, if available for validation.
        contract: Option<ContractFiles>,
    },
}

impl From<Refusal> for PrepareError {
    fn from(refusal: Refusal) -> Self {
        Self::Input(refusal)
    }
}

impl From<ResolveError> for PrepareError {
    fn from(error: ResolveError) -> Self {
        match error {
            ResolveError::Input(refusal) => Self::Input(refusal),
            ResolveError::Configuration { refusal, contract } => {
                Self::Configuration { refusal, contract }
            }
        }
    }
}

impl LanguagePrepared {
    /// The namespace of the configuration: the part that this collector reads.
    pub fn namespace(&self) -> &str {
        &self.config.namespace
    }

    /// Check the collector inputs after the contract has been validated.
    pub fn check_inputs(&self) -> Result<(), Refusal> {
        if self.config.contract.is_some() && !self.config.exclude_test_sources {
            return Err(refused(
                "config",
                "Verification checks production code only. Remove exclude_test_sources = false. Use Discovery to inspect tests.",
            ));
        }
        for relative in &self.config.roots {
            if !self.root.is_dir_or_file(relative, true) {
                return Err(refused(
                    "config",
                    format!("scan root is not a directory or file: {relative}"),
                ));
            }
        }
        if self.config.profile == Profile::TypeScript && !self.root.is_file(&self.config.tsconfig) {
            return Err(refused(
                "config",
                format!(
                    "scan TypeScript config is not a file: {}",
                    self.config.tsconfig
                ),
            ));
        }
        Ok(())
    }

    /// True when `payload` is a valid TOML file containing only an empty `[scan]` stub (or only
    /// the shell's `root` locator) with no measurement settings.
    pub fn is_empty_scan_stub(payload: &[u8]) -> bool {
        config_scope::is_empty_scan_stub(payload)
    }

    /// Return the repository-relative source roots of a single unambiguous standalone project
    /// manifest in `dir`, or `None` when none exists (OD-4).
    pub fn standalone_project_roots(
        dir: &str,
        part_id: &str,
        read_file: impl Fn(&str) -> Result<Option<Vec<u8>>, String>,
        child_dirs: impl Fn(&str) -> Result<Vec<String>, String>,
    ) -> Result<Option<Vec<String>>, String> {
        config_resolve::standalone_project_roots(dir, part_id, read_file, child_dirs)
    }

    /// Reconcile an explicitly prepared TOML configuration against the contract's declared `scan`
    /// scope, refusing any conflicting scope override while inheriting omitted scope fields (OD-4).
    pub fn reconcile_declared_scan(
        &mut self,
        config_path: &str,
        contract_scan: (&str, &[String], &str, Option<&str>),
    ) -> Result<(), Refusal> {
        let declared = DeclaredScan::from_tuple(Some(contract_scan));
        let config = config_resolve::resolve(
            &self.root,
            "",
            TomlSource::Explicit(config_path),
            declared.as_ref(),
            self.config.contract.is_some(),
            None,
        )
        .map_err(|error| match error {
            ResolveError::Input(refusal) | ResolveError::Configuration { refusal, .. } => refusal,
        })?;
        let source_input = self.request.request.source.clone();
        self.language = language(config.profile);
        self.producer = producer::Plan::new(&config);
        self.request = Prepared::new(request(source_input, &config));
        self.config = config;
        Ok(())
    }

    /// Bind validated compiler requirements to the selected producer before collection.
    pub fn bind_contract(&mut self, requirements: &[String]) {
        self.producer.bind(requirements);
    }

    /// Forward contract `scan.exclude` paths to the collector producer without changing request schema.
    pub fn set_excluded(&mut self, excluded: Vec<String>) {
        self.producer.set_excluded(excluded);
    }

    /// Read the language of validated collector facts.
    pub fn language_of(reply: &Ingested) -> archkeel_facts::language::Language {
        language(reply.facts().profile)
    }

    /// Read the configuration and contract without running a collector.
    pub fn prepare(
        identity: &Identity<'_>,
        contract_budget: Option<u64>,
        clock: Option<&PhaseClock>,
        _explorer: bool,
    ) -> Result<LanguagePrepared, PrepareError> {
        let started = clock.map(PhaseClock::now);
        built(test_features())?;
        let root = repository::root_of(identity)?;
        let config = config_resolve::resolve(
            &root,
            "",
            TomlSource::Explicit(identity.config),
            None,
            contract_budget.is_some(),
            contract_budget,
        )?;
        let source_input = repository::verify_source_input(&root, identity)?;
        let contract = config
            .contract
            .as_ref()
            .zip(contract_budget)
            .map(|(path, budget)| ContractFiles::read(root.clone(), path.clone(), budget))
            .transpose()?;
        Ok(finish_prepared(
            root,
            source_input,
            config,
            contract,
            PhaseClock::elapsed(clock, started),
        ))
    }

    /// Expand the prepared scope for Discovery code indexing within the part directory.
    pub fn include_tests(&mut self, part_dir: &str) -> Result<(), Refusal> {
        self.include_project_tests(part_dir, &BTreeSet::new())
    }

    fn include_project_tests(
        &mut self,
        part_dir: &str,
        project_dirs: &BTreeSet<String>,
    ) -> Result<(), Refusal> {
        let sources = config_resolve::code_index_sources(
            &self.root,
            &mut self.config,
            part_dir,
            project_dirs,
            &mut self.producer,
        )?;
        // System Discovery starts from the same part configuration as verification.
        self.config.contract = None;
        self.config.exclude_test_sources = false;
        self.producer.code_index();
        let mut ask = request(self.request.request.source.clone(), &self.config);
        match &mut ask.resolver {
            Resolver::Rust(settings) => settings.code_index = true,
            Resolver::TypeScript(settings) => settings.test_sources = Some(sources),
            Resolver::Python(settings) => settings.code_index = true,
            Resolver::Dart(_) => {}
        }
        self.request = Prepared::new(ask);
        Ok(())
    }
    /// Prepare one part (or a single-part verification) against an already-verified repository
    /// source input and root contract buffer without re-running `root_of`, `git`, or `survey`.
    pub fn prepare_part(
        repo: &ContractFiles,
        part_dir: &str,
        config_source: Option<(&str, bool)>,
        contract_scan: Option<(&str, &[String], &str, Option<&str>)>,
        include_contract: bool,
        clock: Option<&PhaseClock>,
    ) -> Result<LanguagePrepared, PrepareError> {
        let started = clock.map(PhaseClock::now);
        let Some(source_input) = repo.source_input().cloned() else {
            return Err(refused("root", "repository source input was not prepared").into());
        };
        let toml = match config_source {
            None => TomlSource::Absent,
            Some((path, false)) => TomlSource::Explicit(path),
            Some((path, true)) => TomlSource::Optional(path),
        };
        let declared = DeclaredScan::from_tuple(contract_scan);
        let config =
            config_resolve::resolve(repo.root(), part_dir, toml, declared.as_ref(), true, None)?;
        let contract = include_contract
            .then(|| ContractFiles::from_verified(repo.root().clone(), repo.file.clone(), None));
        Ok(finish_prepared(
            repo.root().clone(),
            source_input,
            config,
            contract,
            PhaseClock::elapsed(clock, started),
        ))
    }

    /// Run the collector for a prepared configuration.
    pub fn collect(self, clock: Option<&PhaseClock>, explorer: bool) -> Result<Scanned, Refusal> {
        self.check_inputs()?;
        let LanguagePrepared {
            config,
            root,
            contract,
            request,
            implicit,
            prepared,
            producer,
            ..
        } = self;
        let producer_start = clock.map(PhaseClock::now);
        let manifest = producer.manifest.clone();
        use archkeel_facts::envelope::CollectorFailure;
        let automatic = manifest.is_some();
        let failure = move |error| match error {
            CollectorFailure::Project(reason) if automatic => Refusal::project(reason),
            other => refused("collector", other.to_string()),
        };
        let producer = producer.prepare(&root, &config);
        let producer_prepared = PhaseClock::elapsed(clock, producer_start);
        let prepared = prepared + producer_prepared;
        let receipt = request.request.clone();
        let profile = config.profile;
        let code_index = matches!(&receipt.resolver, archkeel_facts::request::Resolver::Rust(settings)
            if settings.code_index);
        let (reply, collected, validated) = request.collect(
            clock,
            move |request| {
                producer
                    .language(profile, request, explorer)
                    .map_err(failure)
            },
            |facts| {
                crate::producer::check_at(
                    facts,
                    Some((
                        &receipt.source.root,
                        config.exclude_test_sources,
                        code_index,
                    )),
                )
            },
        )?;
        // Time post-admission binding only for profiles that run it (disjoint from `request.collect`).
        let binding = matches!(config.profile, Profile::Python | Profile::Dart)
            .then(|| clock.map(PhaseClock::now))
            .flatten();
        match config.profile {
            Profile::Python => python::bound(&root, reply.reply()),
            Profile::Dart => dart::bound(&root, reply.reply()),
            Profile::TypeScript | Profile::Rust => Ok(()),
        }
        .map_err(|why| refused("collector", why))?;
        let validated = validated + PhaseClock::elapsed(clock, binding);
        Ok(Scanned {
            manifest,
            profile: config.profile,
            roots: config.roots,
            namespace: config.namespace,
            contract: contract.map(|files| files.file),
            request: receipt,
            reply,
            prepared,
            producer_prepared,
            collected,
            validated,
            implicit_test_exclusion: implicit,
            root,
        })
    }

    /// Serialize `test-prep-count` assertions and count only increments from the calling thread.
    #[cfg(feature = "test-prep-count")]
    pub fn with_prep_counts<T>(run: impl FnOnce() -> T) -> T {
        prep_counter::with_prep_counts(run)
    }

    /// Number of `repository::survey` calls recorded inside `with_prep_counts`.
    #[cfg(feature = "test-prep-count")]
    pub fn survey_count() -> usize {
        repository::survey_count()
    }

    /// Number of `git::head` calls recorded inside `with_prep_counts`.
    #[cfg(feature = "test-prep-count")]
    pub fn git_head_count() -> usize {
        git::head_count()
    }

    /// Number of `git::dirty` calls recorded inside `with_prep_counts`.
    #[cfg(feature = "test-prep-count")]
    pub fn git_dirty_count() -> usize {
        git::dirty_count()
    }

    /// Number of `repository::root_of` calls recorded inside `with_prep_counts`.
    #[cfg(feature = "test-prep-count")]
    pub fn root_resolution_count() -> usize {
        repository::root_resolution_count()
    }

    /// Root contract filename read by the collector (exposed only for cross-crate consistency tests).
    #[cfg(feature = "test-prep-count")]
    pub fn contract_file() -> &'static str {
        config::CONTRACT_FILE
    }
}

fn finish_prepared(
    root: repository::Root,
    source_input: SourceInput,
    config: config::Config,
    contract: Option<ContractFiles>,
    prepared: Duration,
) -> LanguagePrepared {
    let request = request(source_input, &config);
    let producer = producer::Plan::new(&config);
    LanguagePrepared {
        contract,
        language: language(config.profile),
        producer,
        root,
        config,
        request: Prepared::new(request),
        // Explorer changes the projection, not the Verification collection scope.
        implicit: false,
        prepared,
    }
}

#[cfg(test)]
#[path = "../tests/unit/lib_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit/rust_tests.rs"]
mod rust_tests;

#[cfg(test)]
#[path = "../tests/unit/work_tests.rs"]
mod work_tests;
