// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Operations on a concrete producer. Detection and collection state stay local to it.
use crate::config::Config;
use crate::config_scope::DeclaredScan;
use crate::observations::{ClaimFailure, Production};
use crate::refusal::{refused, Refusal};
use crate::repository::Root;
use archkeel_facts::data::entry_points::EntryPoints;
use archkeel_facts::envelope::{Facts, Reply};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{Request, Resolver};

/// Preferences for a requested Code index. Each producer applies its own default.
#[derive(Clone, Copy)]
pub struct CodeIndex {
    /// An omitted preference keeps the producer default.
    pub navigation: Option<bool>,
}

/// Optional tool inputs for the Code and decision layers.
#[derive(Default)]
pub struct ToolchainIdentity {
    /// Digest of navigation inputs for this scope.
    pub code: Option<String>,
    /// Digest of authorized compiler inputs for this scope.
    pub compiler: Option<String>,
}

#[derive(Clone, Copy)]
pub(crate) struct Scan<'a> {
    pub(crate) root: &'a str,
    pub(crate) exclude_tests: bool,
    pub(crate) code_index: bool,
}

#[derive(Default)]
pub(crate) struct Files {
    pub(super) excluded: Vec<String>,
    pub(super) manifest: Option<String>,
}

#[derive(Clone, Copy)]
pub(crate) enum TestSources {
    Python,
    TypeScript,
}

impl TestSources {
    pub(crate) fn contains(self, path: &str) -> bool {
        match self {
            Self::Python => archkeel_python_collector::is_test_source(path),
            Self::TypeScript => archkeel_typescript_collector::is_test_source(path),
        }
    }
}

/// The written calls of one name in one file. No call is resolved.
#[derive(Default)]
pub(crate) struct Callers {
    /// Line and function of each call.
    pub(crate) calls: Vec<(i64, String)>,
    /// Lines of unread macros that write the name.
    pub(crate) open_macros: Vec<i64>,
    /// The parser recovered from a syntax error, so calls can be missing.
    pub(crate) partial: bool,
}

/// The collector that reads the written callers of its language.
#[derive(Clone, Copy)]
pub(crate) enum CallerSearch {
    Python,
    Rust,
    TypeScript,
    Java,
    Kotlin,
}

impl CallerSearch {
    /// The written calls of `name` in one file. The path gives the TypeScript script kind.
    pub(crate) fn read(self, path: &str, text: &str, name: &str) -> Result<Callers, String> {
        let (calls, partial) = match self {
            Self::Python => (
                archkeel_python_collector::written_callers(text, name)?,
                false,
            ),
            Self::Rust => {
                let (calls, open_macros) = archkeel_rust_collector::written_callers(text, name)?;
                return Ok(Callers {
                    calls,
                    open_macros,
                    partial: false,
                });
            }
            Self::TypeScript => archkeel_typescript_collector::written_callers(path, text, name)?,
            Self::Java => archkeel_java_collector::written_callers(text, name)?,
            Self::Kotlin => archkeel_kotlin_collector::written_callers(text, name)?,
        };
        Ok(Callers {
            calls,
            partial,
            ..Callers::default()
        })
    }
}

/// Discovery settings and accepted claims. These grant no architecture rule.
pub(crate) struct Registration {
    pub(crate) manifests: &'static [&'static str],
    pub(crate) priority: u8,
    pub(crate) tests: Option<TestSources>,
    pub(super) features: &'static [&'static str],
    pub(super) http_get_routes: bool,
    pub(super) process_launches: bool,
    pub(super) http_gets: bool,
    pub(super) written_targets: bool,
    /// `None` when the producer has no caller search.
    pub(crate) callers: Option<CallerSearch>,
}

impl Registration {
    pub(super) const EXPLICIT_ROOTS: Self = Self {
        manifests: &[],
        priority: u8::MAX,
        tests: None,
        features: &[],
        http_get_routes: false,
        process_launches: false,
        http_gets: false,
        written_targets: false,
        callers: None,
    };
}

/// One file of the scan that a producer reads for entry points.
#[derive(Clone, Copy)]
pub(crate) struct ScannedFile<'a> {
    /// The module identity of the file in the reply.
    pub(crate) module: &'a str,
    /// The repository-relative path of the file.
    pub(crate) path: &'a str,
}

pub(crate) trait Producer {
    type Detection;
    type Prepared;
    const REGISTRATION: Registration = Registration::EXPLICIT_ROOTS;
    fn entry_points(
        _: &Root,
        _: Option<&str>,
        _: &[ScannedFile<'_>],
        _: Option<&Resolver>,
    ) -> Option<EntryPoints> {
        None
    }
    fn detect(
        _: &Root,
        _: &mut Self::Detection,
        _: DetectionInput<'_>,
    ) -> Result<Option<DetectedProject>, Refusal> {
        Ok(None)
    }
    fn configure(config: &Config) -> Resolver;
    fn version(config: &Config) -> Version {
        if config.exclude_test_sources {
            Version::V18
        } else {
            Version::V17
        }
    }
    fn collect(inputs: Self::Prepared, request: Request, explorer: bool) -> Production;
    fn check(facts: &Facts, scanned: Option<Scan<'_>>) -> Result<(), ClaimFailure>;
    fn bind(root: &Root, reply: &Reply) -> Result<(), Refusal> {
        crate::input_binding::bound(root, reply).map_err(|why| refused("collector", why))
    }
}

pub(crate) trait ProjectFiles {
    fn root_name(&self) -> Option<&str>;
    fn read_file(&self, path: &str) -> Result<Option<Vec<u8>>, Refusal>;
    fn is_file(&self, path: &str) -> Result<bool, Refusal>;
    fn is_dir(&self, path: &str) -> Result<bool, Refusal>;
    fn child_names(&self, dir: &str) -> Result<Vec<String>, Refusal>;
}

pub(crate) struct DetectionInput<'a> {
    pub(crate) base_dir: &'a str,
    pub(crate) manifest: &'a str,
    pub(crate) discovery: bool,
}

pub(crate) struct DetectedProject {
    pub(crate) manifest: String,
    pub(crate) scan: DeclaredScan,
    pub(crate) owned_roots: Vec<String>,
}
