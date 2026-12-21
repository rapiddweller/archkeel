// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Operations on a concrete producer. Detection and collection state stay local to it.
use crate::config::Config;
use crate::config_scope::DeclaredScan;
use crate::observations::{ClaimFailure, Production};
use crate::refusal::Refusal;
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

pub(crate) struct Scope<'a> {
    pub inventory: &'a crate::source_inventory::SourceInventory,
    pub index: CodeIndex,
}

pub(crate) struct Contribution {
    pub inventory_version: Option<String>,
    pub identity: ToolchainIdentity,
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

pub(crate) struct Registration {
    pub(crate) manifests: &'static [&'static str],
    pub(crate) priority: u8,
    pub(crate) tests: bool,
}

/// One file of the scan that a producer reads for entry points.
#[derive(Clone, Copy)]
pub(crate) struct ScannedFile<'a> {
    /// The module identity of the file in the reply.
    pub(crate) module: &'a str,
    /// The repository-relative path of the file.
    pub(crate) path: &'a str,
}

/// Evidence families available from a linked producer, independent of rule names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Evidence {
    /// File measurements and declaration inventory.
    Inventory,
    /// Names of imported modules.
    ModuleImports,
    /// Symbols selected at import sites.
    ImportSymbols,

    /// Source constructs.
    Constructs,
    /// Uses of public declarations.
    PublicUses,
    /// Ownership, layout and layer membership.
    ModuleLayout,
    /// Dependency paths and component relationships.
    DependencyGraph,
    /// Declared signatures.
    Signatures,
    /// Symbol-level component ports.
    SymbolPorts,
    /// Symbol-level UML relationships.
    SymbolUml,
    /// Runtime window observations.
    Windows,
}

#[derive(Default)]
pub(crate) struct Plan {
    pub(crate) manifest: Option<String>,
    pub(super) excluded: Vec<String>,
    pub(super) listing: Option<String>,
    pub(super) source_only: bool,
    pub(super) navigation: bool,
}

#[derive(Default)]
pub(crate) struct Detection {
    pub(super) rust: crate::cargo_metadata::CargoMetadata,
}

pub(crate) trait Prepare: Sized + Default {
    fn prepare(
        plan: Plan,
        root: &Root,
        config: &Config,
        receipt: &mut Request,
    ) -> Result<Self, Refusal>;

    #[cfg(test)]
    fn for_test(_: &Request) -> Self {
        Self::default()
    }
}

pub(crate) enum Build {
    Production,
    Test(&'static str),
}
impl Build {
    pub(crate) const fn linked(features: &'static [&'static str]) -> Self {
        match features {
            [] => Self::Production,
            [first, ..] => Self::Test(first),
        }
    }
}

/// When a producer supplies one family of observations.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    /// No support for this family.
    Unsupported,
    /// Available without a compiler.
    Always,
    /// Requires compiler facts.
    WithCompiler,
}

pub(crate) trait Producer {
    const WITH_COMPILER: &'static [Evidence] = &[];
    type Prepared: Prepare + Send + 'static;
    const EVIDENCE: &'static [Evidence];
    const MANIFESTS: &'static [&'static str] = &[];
    const PRIORITY: u8 = 255;
    fn entry_points(
        _: &Root,
        _: Option<&str>,
        _: &[ScannedFile<'_>],
        _: Option<&Resolver>,
    ) -> Option<EntryPoints> {
        None
    }
    const TESTS: bool = false;
    const BUILD: Build = Build::Production;
    // Admission permissions for specific evidence, independent of rule capabilities.
    const ROUTES: bool = false;
    const HTTP_GETS: bool = false;
    const WRITTEN_TARGETS: bool = false;
    fn permissions() -> Permissions {
        Permissions {
            routes: Self::ROUTES,
            http_gets: Self::HTTP_GETS,
            written_targets: Self::WRITTEN_TARGETS,
        }
    }
    fn registration() -> Registration {
        Registration {
            manifests: Self::MANIFESTS,
            priority: Self::PRIORITY,
            tests: Self::TESTS,
        }
    }
    fn detect(
        _: &Root,
        _: &mut Detection,
        _: DetectionInput<'_>,
    ) -> Result<Option<DetectedProject>, Refusal> {
        Ok(None)
    }
    fn configure(config: &Config) -> Resolver;
    fn toolchain(_: &Scope<'_>) -> Result<Option<Contribution>, Refusal> {
        Ok(None)
    }
    fn version(config: &Config) -> Version {
        if config.exclude_test_sources {
            Version::V18
        } else {
            Version::V17
        }
    }
    fn collect(inputs: Self::Prepared, request: Request, explorer: bool) -> Production;
    fn check(facts: &Facts, scanned: Option<Scan<'_>>) -> Result<(), ClaimFailure>;
    fn bind(root: &Root, reply: &Reply) -> Result<(), Refusal>;
    fn is_test(_: &str) -> bool {
        false
    }
    fn code_index(_: &mut Resolver, _: Vec<String>, _: CodeIndex) {}
}

pub(crate) struct Permissions {
    pub(super) routes: bool,
    pub(super) http_gets: bool,
    pub(super) written_targets: bool,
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
