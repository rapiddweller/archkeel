// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! archkeel-collect: the composition between the core and the collectors (AD-406, #1095).
//!
//! It is the only crate that names a language. The core gives it the scan identity: the
//! repository root, the location of the configuration, and the Git head and dirty state that the
//! shell read. It reads the configuration itself, derives the profile, the scan roots, the
//! namespace, the test scope and the resolver settings. It runs the collector for that profile.
//! It gives the store the typed reply and returns the validated
//! reply and the contract bytes, or a `Refusal` that names the part it cannot run. No plugin, no
//! trait: one function selects the collector.
//!
//! Trust: the core trusts the reply because it ran the collector itself; no digest and no reply
//! bytes come from the caller. The caller still chooses the root and the configuration file, and
//! the shell still gives the dirty state as provenance (AD-406 names what stage 2 needs).

#![forbid(unsafe_code)]
#![deny(unreachable_pub)]

mod config;
mod dart;
mod entry_points;
mod facts_lock;
mod file_sizes;
mod git;
mod implicit_scope;
mod outside_reach;
mod producer;
mod progress;
mod python;
mod refusal;
mod repository;
mod run;
mod rustc_facts;
mod rustc_facts_cache;
mod rustc_facts_command;
mod rustc_facts_job;
mod rustc_facts_members;
mod rustc_facts_preparation;
mod rustc_facts_records;
mod rustc_facts_windowed;
mod system;

pub use system::{System, SystemPart};

use std::time::Duration;

use archkeel_store::Ingested;

pub use crate::progress::steps;
use crate::refusal::refused;
pub use crate::refusal::{Refusal, RefusalKind};
pub use crate::repository::{ContractFiles, Over};
pub use crate::run::check;
#[cfg(test)]
pub(crate) use crate::run::reply_of;
use crate::rustc_facts_preparation::facts_cache;
#[cfg(test)]
pub(crate) use crate::rustc_facts_preparation::ALLOW_BUILD;
use archkeel_facts::envelope::{Dirty, EvidenceFacts, Facts, Profile, Reply, Source};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{
    DartSettings, PythonPhase, PythonSettings, Request, Resolver, RustSettings, Scope, Snapshot,
    TypeScriptSettings,
};

/// What the caller gives: the scan identity, never facts.
pub struct Identity<'a> {
    /// The canonical absolute repository root.
    pub root: &'a str,
    /// The repository-relative path of the configuration file.
    pub config: &'a str,
    /// Discover the work tree from `root` only when the caller supplied no explicit root.
    pub discover_root: bool,
    /// An optional claim about `HEAD`; the core reads it and refuses a difference.
    pub git_head: Option<&'a str>,
    /// An optional claim about the work tree; the core reads it and refuses a difference.
    pub dirty: Option<bool>,
}

/// The result of one scan: what the core needs to decide the run.
pub struct Scanned {
    /// The profile whose collector made the reply; the core reads its name (`collector`).
    profile: Profile,
    /// The scan roots of the contract.
    pub roots: Vec<String>,
    /// The namespace of the scanned code.
    pub namespace: String,
    /// The repository path of the root contract and its bytes.
    pub contract: Option<(String, Vec<u8>)>,
    /// The typed collection request that ran.
    pub request: Request,
    /// The reply of the linked collector, validated once by the store.
    pub reply: Ingested,
    /// The time of the configuration, the Git state and the survey, before the collector (#659).
    pub prepared: Duration,
    /// The time of the linked collector, on its own thread.
    pub collected: Duration,
    /// The time of the one validation of the reply by the store, with the checks of its profile.
    pub validated: Duration,
    /// The Explorer default left test sources out because the config states no scope (AD-1119).
    implicit_test_exclusion: bool,
    root: repository::Root,
}

impl Scanned {
    /// Read physical line counts in the selected paths of this repository.
    pub fn file_sizes(
        &self,
        include: &[String],
        exclude: &[String],
        max_lines: u64,
        max_bytes: u64,
    ) -> archkeel_facts::data::file_sizes::FileSizes {
        file_sizes::measure(&self.root, include, exclude, max_lines, max_bytes)
    }
    /// The entry points that the manifests and the files of the scan prove (#2040); `None` when no
    /// reader exists for the language of the scan.
    pub fn entry_points(&self) -> Option<archkeel_facts::data::entry_points::EntryPoints> {
        let files: Vec<(&str, &str)> = (self.reply.reply().facts.files.iter())
            .map(|file| (file.module.as_str(), file.rel_path.as_str()))
            .collect();
        entry_points::read(&self.root, self.profile, &files)
    }

    /// The name of the collector that made the reply: the adapter name that its reply must have.
    pub fn collector(&self) -> &'static str {
        self.profile.as_str()
    }

    /// An inside contract: its identity and bytes, `None` when the path is missing, not a file
    /// or outside the root, and `Over` above `budget` bytes (`read_inside` of the shell).
    pub fn read_inside(
        &self,
        reference: &str,
        budget: u64,
    ) -> Result<Option<(String, Vec<u8>)>, Over> {
        self.root.read(reference, budget)
    }

    /// True when the scan can verify the absence of an exact input.
    pub fn absent_input(&self, path: &str) -> bool {
        self.root.absent(path)
    }
}

/// The system document that the configuration of `identity` names, or `None` for the
/// configuration of one scan (AD-616). It is read with the safe reader of the scan.
pub fn read_system(identity: &Identity<'_>) -> Result<Option<System>, Refusal> {
    if !identity.config.ends_with(".json") {
        return Ok(None);
    }
    repository::safe_config(identity.config)?;
    system::read(&root_of(identity)?, identity.config)
}

/// The test features of the linked collectors. A build with one cannot give an accepted reply.
pub(crate) fn test_features() -> &'static [&'static str] {
    [
        archkeel_python_collector::TEST_FEATURES,
        archkeel_dart_collector::TEST_FEATURES,
        archkeel_rust_collector::TEST_FEATURES,
        archkeel_typescript_collector::TEST_FEATURES,
    ]
    .into_iter()
    .find(|features| !features.is_empty())
    .unwrap_or_default()
}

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

/// A typed request planned for the bounded collector and Store path.
pub(crate) struct Prepared<R, S> {
    request: Request<R, S>,
}

trait CollectRequest {
    fn check(&self) -> Result<(), String>;
    fn roots(&self) -> &[String];
    fn scope_matches(&self, scope: &[String]) -> bool;
}

impl CollectRequest for Request {
    fn check(&self) -> Result<(), String> {
        self.validate()
    }

    fn roots(&self) -> &[String] {
        &self.scope.roots
    }

    fn scope_matches(&self, scope: &[String]) -> bool {
        scope.len() == self.scope.roots.len()
            && scope.iter().zip(&self.scope.roots).all(|(label, root)| {
                label == root
                    || label == &format!("{root}/**")
                    || label == root.trim_end_matches('/')
                    || label == &format!("{}/**", root.trim_end_matches('/'))
            })
    }
}

impl CollectRequest
    for Request<archkeel_facts::request::SourceKind, archkeel_facts::request::SourceScope>
{
    fn check(&self) -> Result<(), String> {
        self.validate()
    }

    fn roots(&self) -> &[String] {
        &self.scope.roots
    }

    fn scope_matches(&self, scope: &[String]) -> bool {
        scope == self.scope.roots
    }
}

trait CollectedFacts: archkeel_store::StoreFacts {
    fn source(&self) -> &Source;
    fn selected_files(&self) -> &[String];
}

impl CollectedFacts for Facts {
    fn source(&self) -> &Source {
        &self.source
    }

    fn selected_files(&self) -> &[String] {
        &self.coverage.selected_files
    }
}

impl CollectedFacts for EvidenceFacts {
    fn source(&self) -> &Source {
        &self.source
    }

    fn selected_files(&self) -> &[String] {
        &self.coverage.selected_files
    }
}

impl<R: Clone + Send, S: Clone + Send> Prepared<R, S>
where
    Request<R, S>: CollectRequest,
{
    fn new(request: Request<R, S>) -> Self {
        Self { request }
    }

    fn collect<F: CollectedFacts + Send>(
        self,
        clock: Option<&impl Fn() -> Duration>,
        produce: impl FnOnce(Request<R, S>) -> Result<Reply<F>, String> + Send,
        check: impl FnOnce(&F) -> Result<(), String>,
    ) -> Result<(archkeel_store::Ingested<F>, Duration, Duration), Refusal> {
        run::collect_timed(
            clock,
            move || {
                self.request.check()?;
                let snapshot = self.request.snapshot.clone();
                let receipt = self.request.clone();
                let reply = produce(self.request)?;
                let source = reply.facts.source();
                if source.git_head != snapshot.git_head || source.dirty != snapshot.dirty {
                    return Err("the reply names another snapshot".to_owned());
                }
                if !receipt.scope_matches(&source.scope) {
                    return Err("the reply names another scope".to_owned());
                }
                if reply.facts.selected_files().iter().any(|file| {
                    let parts: Vec<_> = file
                        .split('/')
                        .filter(|part| !part.is_empty() && *part != ".")
                        .collect();
                    !receipt.roots().iter().any(|root| {
                        let prefix: Vec<_> = root
                            .split('/')
                            .filter(|part| !part.is_empty() && *part != ".")
                            .collect();
                        parts.starts_with(&prefix)
                    })
                }) {
                    return Err("a selected file is outside the requested scope".to_owned());
                }
                Ok(reply)
            },
            check,
        )
    }
}

impl LanguagePrepared {
    /// Run the collector for a prepared configuration.
    pub fn collect(
        self,
        clock: Option<&impl Fn() -> Duration>,
        explorer: bool,
    ) -> Result<Scanned, Refusal> {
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
        let producer = producer.prepare(&root, &config);
        let receipt = request.request.clone();
        let profile = config.profile;
        let collected_reply = request.collect(
            clock,
            move |request| producer.language(profile, request, explorer),
            check,
        );
        let (reply, collected, validated) = collected_reply?;
        let bound = match config.profile {
            Profile::Python => python::bound(&root, reply.reply()),
            Profile::Dart => dart::bound(&root, reply.reply()),
            Profile::TypeScript | Profile::Rust => Ok(()),
        };
        bound.map_err(|why| refused("collector", why))?;
        Ok(Scanned {
            profile: config.profile,
            roots: config.roots,
            namespace: config.namespace,
            contract: contract.map(|files| files.file),
            request: receipt,
            reply,
            prepared,
            collected,
            validated,
            implicit_test_exclusion: implicit,
            root,
        })
    }
}

fn language(profile: Profile) -> archkeel_facts::language::Language {
    use archkeel_facts::language::Language;
    match profile {
        Profile::Python => Language::Python,
        Profile::Dart => Language::Dart,
        Profile::TypeScript => Language::TypeScript,
        Profile::Rust => Language::Rust,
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

impl LanguagePrepared {
    /// Check the collector inputs after the contract has been validated.
    pub fn check_inputs(&self) -> Result<(), Refusal> {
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

    /// Bind validated compiler requirements to the selected producer before collection.
    pub fn bind_contract(
        &mut self,
        premise: bool,
        requirements: &[String],
    ) -> Result<(), String> {
        self.producer.bind(premise, requirements)
    }

    /// Read the language of validated collector facts.
    pub fn language_of(reply: &Ingested) -> archkeel_facts::language::Language {
        language(reply.reply().facts.profile)
    }
}

impl LanguagePrepared {
    /// Read the configuration and contract without running a collector.
    pub fn prepare(
        identity: &Identity<'_>,
        contract_budget: Option<u64>,
        clock: Option<&impl Fn() -> Duration>,
        _explorer: bool,
    ) -> Result<LanguagePrepared, PrepareError> {
        let started = clock.map(|now| now());
        built(test_features())?;
        let root = root_of(identity)?;
        let (root, config) = read_config(root, identity.config, contract_budget)?;
        let root_text = root
            .path()
            .to_str()
            .ok_or_else(|| refused("root", "the root is not UTF-8"))?;
        // Explorer changes the projection, not the Verification collection scope.
        let implicit = false;
        let head = git::head(root.path()).map_err(|why| refused("git head", why))?;
        if let Some(claimed) = identity.git_head {
            if head != claimed {
                return Err(refused(
                    "git head",
                    format!("the shell names the commit {claimed}, and HEAD is {head}"),
                )
                .into());
            }
        }
        repository::survey(&root).map_err(|why| refused("work budget", why))?;
        let dirty = git::dirty(root.path()).map_err(|why| refused("dirty", why))?;
        if identity.dirty.is_some_and(|claimed| claimed != dirty) {
            return Err(refused("dirty", "the request differs from the repository").into());
        }
        let snapshot = Snapshot {
            root: root_text.to_owned(),
            git_head: head,
            dirty: Dirty::Known(dirty),
        };
        let request = request(snapshot, &config);
        let prepared = clock
            .zip(started)
            .map_or(Duration::ZERO, |(now, start)| now() - start);
        let contract = config
            .contract
            .as_ref()
            .zip(contract_budget)
            .map(|(path, budget)| ContractFiles::read(root.clone(), path.clone(), budget))
            .transpose()?;
        Ok(LanguagePrepared {
            contract,
            language: language(config.profile),
            producer: producer::Plan::new(&config),
            root,
            config,
            request: Prepared::new(request),
            implicit,
            prepared,
        })
    }
}

/// A build of a collector with a test feature reads planted faults from the environment
/// (`plant.rs`), so it gives no reply that the core accepts (AD-406, #1099).
fn built(features: &[&str]) -> Result<(), Refusal> {
    match features.first() {
        None => Ok(()),
        Some(feature) => Err(refused(
            "build",
            format!("the linked collector has the test feature {feature}"),
        )),
    }
}

/// The repository root of `identity`: the supplied root, or its work tree when the shell supplied
/// no explicit root.
fn root_of(identity: &Identity<'_>) -> Result<repository::Root, Refusal> {
    let supplied = repository::Root::of(identity.root).map_err(|why| refused("root", why))?;
    if !identity.discover_root {
        return Ok(supplied);
    }
    let repository = git::root(supplied.path()).map_err(|why| refused("root", why))?;
    let text = repository
        .to_str()
        .ok_or_else(|| refused("root", "the root is not UTF-8"))?;
    repository::Root::of(text).map_err(|why| refused("root", why))
}

/// Carry the named contract even if the configuration cannot run.
fn read_config(
    root: repository::Root,
    path: &str,
    contract_budget: Option<u64>,
) -> Result<(repository::Root, config::Config), PrepareError> {
    repository::safe_config(path).map_err(|refusal| PrepareError::Configuration {
        refusal,
        contract: None,
    })?;
    let payload = match root.read(path, repository::MAX_CONFIG_BYTES) {
        Ok(Some((_, payload))) => payload,
        Ok(None) => return Err(refused("config", format!("cannot read {path}")).into()),
        Err(Over(_)) => {
            return Err(PrepareError::Configuration {
                refusal: refused("config", format!("{path} is too large")),
                contract: None,
            })
        }
    };
    match config::parse(&payload, path, contract_budget.is_some()) {
        Ok(config) => Ok((root, config)),
        Err(config::Rejected { reason, contract }) => {
            let refusal = match reason {
                config::Refused::Invalid(why) => refused("config", why),
                config::Refused::Unsupported(part, why) => refused(part, why),
            };
            let contract = contract
                .zip(contract_budget)
                .map(|(path, budget)| ContractFiles::read(root, path, budget))
                .transpose()?;
            Err(PrepareError::Configuration { refusal, contract })
        }
    }
}

/// Build the request and its scope from the verified snapshot and configuration.
fn request(snapshot: Snapshot, config: &config::Config) -> Request {
    let version = match (config.profile, config.exclude_test_sources) {
        (Profile::Python, _) => Version::V10,
        (_, true) => Version::V9,
        (_, false) => Version::V8,
    };
    let resolver = match config.profile {
        Profile::Rust => Resolver::Rust(RustSettings {}),
        Profile::Python => Resolver::Python(PythonSettings {
            phase: PythonPhase::Imports,
            import_roots_ambiguous: config.import_roots_ambiguous,
            python: config.python.clone(),
            interpreter: None,
        }),
        Profile::Dart => Resolver::Dart(DartSettings {}),
        Profile::TypeScript => Resolver::TypeScript(TypeScriptSettings {
            tsconfig: config.tsconfig.clone(),
            bundler: config.bundler,
        }),
    };
    Request {
        protocol_version: version,
        snapshot,
        scope: Scope {
            roots: config.roots.clone(),
            namespace: config.namespace.clone(),
            exclude_test_sources: version
                .has_test_scope()
                .then_some(config.exclude_test_sources),
        },
        resolver,
    }
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;

#[cfg(test)]
mod rust_tests;

#[cfg(test)]
#[path = "work_tests.rs"]
mod work_tests;
