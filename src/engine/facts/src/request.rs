// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Typed collection requests for protocols 17 to 19. The wire schema rejects unknown fields.
//! Validation also checks constraints across fields, such as overlapping roots.

mod paths;

mod syntax;
pub use syntax::{JavaSettings, KotlinSettings, SyntaxSettings};

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};

pub use crate::cargo::{
    CargoCited, CargoDependency, CargoDependencyKind, CargoEdition, CargoLockFile,
    CargoLockPackage, CargoMetadataSnapshot, CargoMetadataState, CargoOverrides, CargoPackage,
    CargoProblem, CargoTarget, CargoTargetKind, CargoWorkspace,
};
use crate::envelope::source::Dirty;
pub use crate::envelope::source::SourceKind;
use crate::identity::is_identifier;
use crate::language::Language;
use crate::protocol::Version;
use crate::pyminor::PythonVersion;
use paths::{check_roots, is_absolute, relative, text};

/// One collection request. `R` is the settings of the language: the whole `Resolver` as the wire
/// has it, or the settings of one language after the collector has chosen it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request<R = Resolver, S = Scope> {
    /// The protocol version that the reply must use.
    #[serde(deserialize_with = "version")]
    pub protocol_version: Version,
    /// The source that the collector reads.
    pub source: SourceInput,
    /// The files that the collector reads.
    pub scope: S,
    /// The resolver settings of the language.
    pub resolver: R,
}

/// A request for the TypeScript collector.
pub type TypeScriptRequest = Request<TypeScriptSettings>;
/// A request for the Rust collector.
pub type RustRequest = Request<RustSettings>;
/// A request for the Python collector (19.0.0).
pub type PythonRequest = Request<PythonSettings>;
/// A request for the Dart collector (17.0.0 or 18.0.0).
pub type DartRequest = Request<DartSettings>;
/// A linked Java syntax request.
pub type JavaRequest = Request<JavaSettings>;
/// A linked Kotlin syntax request.
pub type KotlinRequest = Request<KotlinSettings>;

/// The identity of the source that the collector reads: its root, its commit and its dirty state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceInput {
    /// The absolute root of the source tree.
    pub root: String,
    /// The commit that the tree is at.
    pub git_head: String,
    /// `true`, `false` or `"unknown"`, echoed back in the reply.
    #[serde(deserialize_with = "dirty")]
    pub dirty: Dirty,
}

/// The part of the source tree to read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    /// Nonempty relative paths that stay inside the source tree and neither repeat nor overlap.
    pub roots: Vec<String>,
    /// A dotted namespace.
    pub namespace: String,
    /// Present exactly in an 18.0.0 request (AD-313).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "bool")]
    pub exclude_test_sources: Option<bool>,
}

/// Paths in a selected source that need no language namespace.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceScope {
    /// Nonempty repository-relative paths that do not overlap.
    pub roots: Vec<String>,
}

impl Request<SourceKind, SourceScope> {
    /// Validate source paths without applying language namespace rules.
    pub fn validate(&self) -> Result<(), String> {
        self.source.check()?;
        if self.protocol_version.is_python() {
            return Err("protocol 19.0.0 requires the Python resolver".to_owned());
        }
        if self.scope.roots.is_empty() {
            return Err("scope.roots must be a nonempty array".to_owned());
        }
        check_roots(&self.scope.roots)
    }
}

/// The settings of one language. The tag is the language that the collector reads.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "language", deny_unknown_fields)]
pub enum Resolver {
    /// The settings of the TypeScript resolver.
    #[serde(rename = "typescript")]
    TypeScript(TypeScriptSettings),
    /// The settings of the Rust resolver.
    #[serde(rename = "rust")]
    Rust(RustSettings),
    /// The settings of the Python resolver.
    #[serde(rename = "python")]
    Python(PythonSettings),
    /// The settings of the Dart resolver.
    #[serde(rename = "dart")]
    Dart(DartSettings),
    /// A linked syntax resolver. Serialize its language tag for identity only.
    #[serde(untagged)]
    #[schemars(skip, !untagged)]
    Syntax(SyntaxResolver),
}

/// The resolvers that a request can carry. An untagged variant hides the field that serde refuses.
#[derive(Deserialize)]
#[serde(tag = "language", rename_all = "lowercase", deny_unknown_fields)]
enum WireResolver {
    TypeScript(TypeScriptSettings),
    Rust(RustSettings),
    Python(PythonSettings),
    Dart(DartSettings),
}

impl<'de> Deserialize<'de> for Resolver {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match WireResolver::deserialize(deserializer)? {
            WireResolver::TypeScript(settings) => Self::TypeScript(settings),
            WireResolver::Rust(settings) => Self::Rust(settings),
            WireResolver::Python(settings) => Self::Python(settings),
            WireResolver::Dart(settings) => Self::Dart(settings),
        })
    }
}

/// The request identity of a linked syntax collector.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SyntaxResolver {
    language: Language,
    /// Whether Discovery requests the written call inventory.
    #[serde(skip)]
    pub code_index: bool,
}

/// The settings of the TypeScript collector.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TypeScriptSettings {
    /// A native Discovery request also reads these test files.
    #[serde(skip)]
    pub test_sources: Option<Vec<String>>,
    /// A relative path that stays inside the source tree.
    pub tsconfig: String,
    /// The host writes `bundler` only when it is true, so false has one form: absent.
    #[serde(
        default,
        skip_serializing_if = "is_false",
        deserialize_with = "only_true"
    )]
    #[schemars(schema_with = "always_true")]
    pub bundler: bool,
    /// The manifest and selected page that establish one assembled script context.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assembly: Option<TypeScriptAssembly>,
}

/// Inputs that identify an assembled script in a selected HTML page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TypeScriptAssembly {
    /// The ordered assembly manifest, relative to the source tree.
    pub manifest: String,
    /// The emitted HTML page, relative to the source tree.
    pub page: String,
}

/// The Rust collector has no wire settings: its resolver is `{"language": "rust"}`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RustSettings {
    /// A native Discovery request also reads test-only source definitions.
    #[serde(skip)]
    pub code_index: bool,
    /// The core selected rust-analyzer navigation for a code index (AD-4412).
    #[serde(skip)]
    pub analyzer: Option<RustAnalyzer>,
    /// Typed Cargo metadata prepared by `archkeel-runner` (#2914).
    /// Defaults to `NotProvided`, which yields `UNKNOWN` in the Rust collector.
    #[serde(skip)]
    pub cargo_metadata: CargoMetadataState,
}

/// The in-process inputs of the rust-analyzer navigation producer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RustAnalyzer {
    /// The `library` directory of `rust-src` of the pinned toolchain, when the runner found it.
    pub library: Option<String>,
    /// The command line of the worker process that runs rust-analyzer. `None` runs it in this
    /// process; only a test does so, because a crash of the analyzer then ends the scan.
    pub worker: Option<Vec<String>>,
}

/// The Dart collector has no settings: its resolver is `{"language": "dart"}`, as
/// `ir/protocol.DartSettings` writes it. Protocol 19.0.0 stays Python only (AD-334, AD-368).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DartSettings {}

/// The settings of the Python collector (AD-334). Only protocol 19.0.0 carries them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PythonSettings {
    /// A native Discovery request also reads explicit test file roots.
    #[serde(skip)]
    pub code_index: bool,
    /// The phase of the Python collection.
    pub phase: PythonPhase,
    /// Conflicting build metadata leaves the runtime import roots unknown.
    #[serde(
        default,
        skip_serializing_if = "is_false",
        deserialize_with = "only_true"
    )]
    #[schemars(schema_with = "always_true")]
    pub import_roots_ambiguous: bool,
    /// The configured target version, when the scan names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub python: Option<String>,
    /// A legacy interpreter description from an older caller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interpreter: Option<Interpreter>,
}

closed! {
    /// The part of the Python collection that the request asks for. Slice 1 has the import survey.
    pub enum PythonPhase {
        /// The import survey.
        Imports = "imports",
    }
}

/// What the host interpreter is, as one isolated child (`python -I`) sees it. The host builds it
/// in one function (`analyzer/interpreter.py`); the collector reads it and never runs Python.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Interpreter {
    /// `platform.python_version()`, for example `3.11.12`: the version that the facts claim.
    #[schemars(with = "String")]
    pub version: PythonVersion,
    /// `sys.stdlib_module_names`, sorted.
    pub stdlib_module_names: Vec<String>,
    /// `sys.builtin_module_names`, sorted. The set depends on the build, not on the version.
    pub builtin_module_names: Vec<String>,
}

fn version<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Version, D::Error> {
    Version::deserialize(deserializer).map_err(|_| {
        let known: Vec<&str> = Version::ALL
            .iter()
            .map(|version| version.as_str())
            .collect();
        serde::de::Error::custom(format!(
            "unsupported collection protocol version, expected one of {}",
            known.join(", ")
        ))
    })
}

fn dirty<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Dirty, D::Error> {
    Dirty::deserialize(deserializer)
        .map_err(|_| serde::de::Error::custom("source.dirty must be a boolean or unknown"))
}

fn always_true(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    ::schemars::json_schema!({"const": true})
}

fn is_false(value: &bool) -> bool {
    !value
}

fn only_true<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    match bool::deserialize(deserializer)? {
        true => Ok(true),
        false => Err(serde::de::Error::custom(
            "resolver.bundler must be true when present",
        )),
    }
}

impl<R> Request<R> {
    /// Check the source and the scope. Each language checks its settings separately.
    pub fn check(&self) -> Result<(), String> {
        self.source.check()?;
        self.scope.check(self.protocol_version)
    }

    /// Whether the collector leaves the test sources out.
    pub fn excludes_test_sources(&self) -> bool {
        self.scope.exclude_test_sources.unwrap_or(false)
    }

    fn try_map<T>(self, map: impl FnOnce(R) -> Result<T, String>) -> Result<Request<T>, String> {
        Ok(Request {
            protocol_version: self.protocol_version,
            source: self.source,
            scope: self.scope,
            resolver: map(self.resolver)?,
        })
    }
}

impl Request {
    /// The request for the TypeScript collector, or the message when it is for another language.
    pub fn typescript(self) -> Result<TypeScriptRequest, String> {
        self.try_map(|resolver| match resolver {
            Resolver::TypeScript(settings) => Ok(settings),
            _ => Err("TypeScript collector requires the TypeScript resolver".into()),
        })
    }

    /// The request for the Rust collector, or the message when it is for another language.
    pub fn rust(self) -> Result<RustRequest, String> {
        self.try_map(|resolver| match resolver {
            Resolver::Rust(settings) => Ok(settings),
            _ => Err("Rust collector requires the Rust resolver".into()),
        })
    }

    /// The request for the Python collector, or the message when it is for another language.
    pub fn python(self) -> Result<PythonRequest, String> {
        self.try_map(|resolver| match resolver {
            Resolver::Python(settings) => Ok(settings),
            _ => Err("Python collector requires the Python resolver".into()),
        })
    }

    /// The request for the Dart collector, or the message when it is for another language.
    pub fn dart(self) -> Result<DartRequest, String> {
        self.try_map(|resolver| match resolver {
            Resolver::Dart(settings) => Ok(settings),
            _ => Err("Dart collector requires the Dart resolver".into()),
        })
    }

    /// Select the typed request for a linked syntax collector.
    pub fn syntax<S: SyntaxSettings>(self) -> Result<Request<S>, String> {
        let language = S::profile().language();
        self.try_map(|resolver| match resolver {
            Resolver::Syntax(settings) if settings.language == language => {
                Ok(S::with_code_index(settings.code_index))
            }
            _ => {
                let name = language.display_name();
                Err(format!("{name} collector requires the {name} resolver"))
            }
        })
    }

    /// Check the request, settings included.
    pub fn validate(&self) -> Result<(), String> {
        self.check()?;
        let language = self.resolver.language();
        if language.source_extensions().next().is_none() {
            return Err(format!(
                "{} has no registered source extension",
                language.display_name()
            ));
        }
        // The one rule for an empty namespace: Python import roots and JVM source sets (AD-4469).
        if self.scope.namespace.is_empty() && !language.open_namespace() {
            return Err(format!(
                "The namespace is empty. {} needs the name of its top package, such as `shop`.",
                language.display_name()
            ));
        }
        let python = matches!(self.resolver, Resolver::Python(_));
        match (python, self.protocol_version.is_python()) {
            (true, false) => return Err("the Python resolver requires protocol 19.0.0".into()),
            (false, true) => return Err("protocol 19.0.0 requires the Python resolver".into()),
            _ => {}
        }
        if let Resolver::Python(settings) = &self.resolver {
            if settings.import_roots_ambiguous && !self.scope.namespace.is_empty() {
                return Err("import_roots_ambiguous needs Python import roots".into());
            }
        }
        self.resolver.check()
    }
}

impl SourceInput {
    fn check(&self) -> Result<(), String> {
        text(&self.root, "source.root")?;
        if !is_absolute(&self.root) {
            return Err("source.root must be an absolute path".to_owned());
        }
        text(&self.git_head, "source.git_head")
    }
}

impl Scope {
    fn check(&self, version: Version) -> Result<(), String> {
        if self.exclude_test_sources.is_some() != version.has_test_scope() {
            return Err("scope fields mismatch".to_owned());
        }
        if !self.namespace.is_empty() {
            text(&self.namespace, "scope.namespace")?;
            if !self.namespace.split('.').all(is_identifier) {
                return Err("scope.namespace must be a dotted namespace".to_owned());
            }
        }
        if self.roots.is_empty() {
            return Err("scope.roots must be a nonempty array".to_owned());
        }
        check_roots(&self.roots)?;
        Ok(())
    }
}

impl Resolver {
    /// Configure a linked syntax request for the profile of its typed settings.
    pub fn syntax<S: SyntaxSettings>() -> Self {
        Self::Syntax(SyntaxResolver {
            language: S::profile().language(),
            code_index: false,
        })
    }

    /// The language named by the resolver configuration.
    pub fn language(&self) -> Language {
        match self {
            Self::TypeScript(_) => Language::TypeScript,
            Self::Rust(_) => Language::Rust,
            Self::Python(_) => Language::Python,
            Self::Dart(_) => Language::Dart,
            Self::Syntax(settings) => settings.language,
        }
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        match self {
            Resolver::TypeScript(settings) => {
                relative(&settings.tsconfig, "resolver.tsconfig")?;
                if let Some(assembly) = &settings.assembly {
                    relative(&assembly.manifest, "resolver.assembly.manifest")?;
                    relative(&assembly.page, "resolver.assembly.page")?;
                }
                Ok(())
            }
            Resolver::Rust(_) | Resolver::Dart(_) | Resolver::Syntax(_) => Ok(()),
            Resolver::Python(settings)
                if settings.python.is_some() && settings.interpreter.is_some() =>
            {
                Err(
                    "a Python request cannot name both a target and a legacy interpreter"
                        .to_owned(),
                )
            }
            Resolver::Python(settings) => settings
                .interpreter
                .as_ref()
                .map_or(Ok(()), Interpreter::check),
        }
    }
}

impl Interpreter {
    fn check(&self) -> Result<(), String> {
        module_names(&self.stdlib_module_names, "stdlib_module_names")?;
        module_names(&self.builtin_module_names, "builtin_module_names")
    }
}

fn module_names(names: &[String], field: &str) -> Result<(), String> {
    let label = format!("resolver.interpreter.{field}");
    if !names.iter().all(|name| is_identifier(name)) {
        return Err(format!("{label} must hold module names"));
    }
    if names.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(format!("{label} must be sorted and unique"));
    }
    Ok(())
}
