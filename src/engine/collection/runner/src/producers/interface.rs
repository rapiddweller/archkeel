// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Operations on a concrete producer. Detection and collection state stay local to it.
use super::project_files::ProjectTree;
use crate::config::Config;
use crate::config_scope::DeclaredScan;
use crate::observations::{ClaimFailure, Production};
use crate::refusal::{refused, Refusal};
use crate::repository::Root;
use crate::source_inventory::ExtraInput;
use archkeel_facts::data::entry_points::EntryPoints;
use archkeel_facts::envelope::{Facts, Reply};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{Request, Resolver};
use archkeel_source::ReadScope;

#[derive(Default)]
pub(crate) struct Detection {
    pub(super) cargo_names: std::collections::BTreeMap<std::path::PathBuf, String>,
}

/// Preferences for a requested Code index. Each producer applies its own default.
#[derive(Clone, Copy)]
pub struct CodeIndex {
    /// An omitted preference keeps the producer default.
    pub navigation: Option<bool>,
}

/// Optional inputs outside the source listing for the Base, Code and decision layers.
#[derive(Default)]
pub struct ToolchainIdentity {
    /// Digest of the extra inputs that the selected producers read, also when Git ignores them.
    pub base: Option<String>,
    /// Digest of navigation inputs for this scope.
    pub code: Option<String>,
    /// Digest of authorized compiler inputs for this scope.
    pub compiler: Option<String>,
}

impl ToolchainIdentity {
    pub(super) fn digest(inputs: &impl serde::Serialize) -> Result<String, Refusal> {
        serde_json::to_vec(inputs)
            .map(|bytes| archkeel_facts::identity::sha256_hex(&bytes))
            .map_err(|why| refused("collector", format!("cannot encode extra inputs: {why}")))
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Scan<'a> {
    pub(crate) root: &'a str,
    pub(crate) exclude_tests: bool,
    pub(crate) code_index: bool,
}

pub(crate) struct Files {
    pub(super) scope: archkeel_source::ReadScope,
    pub(super) excluded: Vec<String>,
    pub(super) manifest: Option<String>,
    pub(super) verification: bool,
    pub(super) member_types: bool,
}

#[cfg(test)]
impl Files {
    pub(super) fn for_test() -> Self {
        Self {
            scope: archkeel_source::ReadScope::Whole,
            excluded: Vec::new(),
            manifest: None,
            verification: false,
            member_types: false,
        }
    }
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

#[derive(Clone, Copy)]
pub(super) enum CodeTool {
    Jdk,
}

impl CodeTool {
    pub(super) fn identity(self, root: &str) -> Result<String, Refusal> {
        match self {
            Self::Jdk => archkeel_java_collector::code_tool(root),
        }
        .map_err(|why| refused("collector", why))
    }
}

#[derive(Clone, Copy)]
pub(crate) enum DirManifest {
    JvmModule,
}

/// Discovery settings and accepted claims. These grant no architecture rule.
pub(crate) struct Registration {
    pub(crate) manifests: &'static [&'static str],
    /// Matches a manifest whose name depends on its directory, beside `manifests`.
    pub(crate) dir_manifest: Option<DirManifest>,
    pub(crate) priority: u8,
    pub(crate) tests: Option<TestSources>,
    /// The extra input that the producer reads beside a listed file, for example its lock.
    pub(crate) extra_input: Option<ExtraInput>,
    /// Installed files visible to this producer outside the project listing.
    pub(crate) installed: Option<&'static str>,
    /// The tool outside the repository that a code index of this producer reads.
    pub(super) code_tool: Option<CodeTool>,
    /// The collector reads only the Git inventory of the run (#3013). A collector without it still
    /// reads the whole tree until it moves.
    // A migration switch with a fixed end: the PR that moves the last collector removes this field.
    pub(crate) reads_inventory: bool,
    pub(super) features: &'static [&'static str],
    pub(super) http_get_routes: bool,
    pub(super) process_launches: bool,
    pub(super) http_gets: bool,
    pub(super) written_targets: bool,
}

impl Registration {
    pub(super) const EXPLICIT_ROOTS: Self = Self {
        manifests: &[],
        dir_manifest: None,
        priority: u8::MAX,
        tests: None,
        extra_input: None,
        installed: None,
        code_tool: None,
        reads_inventory: false,
        features: &[],
        http_get_routes: false,
        process_launches: false,
        http_gets: false,
        written_targets: false,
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
    type Prepared;
    const REGISTRATION: Registration;
    fn entry_points(
        _: &Root,
        _: Option<&str>,
        _: &[ScannedFile<'_>],
        _: Option<&Resolver>,
        _: &archkeel_source::ReadScope,
    ) -> Option<EntryPoints> {
        None
    }
    fn detect(
        _: &mut ProjectTree<'_>,
        _: &mut Detection,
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
    fn bind(root: &Root, scope: &ReadScope, reply: &Reply) -> Result<(), Refusal> {
        crate::input_binding::bound(root, scope, reply).map_err(|why| refused("collector", why))
    }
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
    /// Why the search did not use the folders that the project declares.
    pub(crate) unused_declaration: Option<String>,
}
