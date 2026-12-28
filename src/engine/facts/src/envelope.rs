// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT
//! The closed envelope of a collector reply (AD-346).
use crate::door::WrittenSites;
pub use crate::envelope_vocab::{
    ConstructSupport, ProtocolVersion, RequirementState, ResolutionFeature, Role, SectionName,
};
use crate::identity::sha256_hex;
use crate::ids::{EvidenceId, FactId, ModuleName, PackageName};
use crate::indirect_calls::IndirectCalls;
pub use crate::language::Profile;
use crate::limitation::Limitation;
use crate::page_load::PageLoad;
use crate::sections::Section;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod no_entries;
pub use crate::nested::{DirectCall, SourceCallCandidate};
pub use no_entries::NoEntries;

/// A request measured by the linked TypeScript collector.
#[derive(Clone, Debug, PartialEq)]
pub struct HttpGet {
    /// The enclosing definition observed by the same collector.
    pub source: FactId,
    /// The call site.
    pub call: EvidenceId,
    /// The import that binds the HTTP client.
    pub import: EvidenceId,
    /// The literal URL, if it is written directly in the call.
    pub url: Option<String>,
}

/// A route in a bounded Python application registration.
#[derive(Clone, Debug, PartialEq)]
pub struct HttpGetRoute {
    /// The application name as written.
    pub app: String,
    /// The path in the registration.
    pub route: String,
    /// The handler declaration.
    pub handler: FactId,
    /// The decorator that binds this handler to the path.
    pub decorator: EvidenceId,
    /// The handler definition.
    pub definition: EvidenceId,
    /// The framework import and the application constructor.
    pub registration: [EvidenceId; 2],
}

/// A process operation observed by the linked language resolver.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcessLaunch {
    /// The enclosing definition, when a function holds the site.
    pub source: Option<FactId>,
    /// The written call.
    pub call: EvidenceId,
    /// The import that binds the launch operation.
    pub import: EvidenceId,
    /// The literal absolute path when the call selects it without a shell or override.
    pub executable: Option<String>,
}

/// A closed object of the envelope: an unknown key is a decode error.
macro_rules! object {
    ($(#[$doc:meta])* pub struct $name:ident { $($(#[$attr:meta])* pub $field:ident: $ty:ty,)* }) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            $($(#[$attr])* pub $field: $ty,)*
        }
    };
}

/// One reply of a collector. The default facts are those of language producers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply<F = Facts> {
    /// The protocol version of the reply.
    pub protocol_version: ProtocolVersion,
    /// Reserved; always empty.
    pub provider_sources: NoEntries,
    /// The facts of the reply.
    pub facts: F,
}

impl<F> Reply<F> {
    /// Borrow the observations. The envelope alone does not establish trust.
    pub fn observations(&self) -> &F {
        &self.facts
    }
}

impl Reply {
    /// Complete a collection before admission. After validation, callers get only shared references.
    pub fn collection_mut(&mut self) -> &mut Facts {
        &mut self.facts
    }
}

pub(crate) mod source;
pub use source::{
    Coverage, Dirty, EntityFact, EntityKind, Evidence, EvidenceFacts, Input, Source,
    SourceFileFact, UnknownDirty,
};

object! {
    /// The facts of a reply.
    #[derive(JsonSchema)]
    pub struct Facts {
        /// The profile of the analyzer.
        pub profile: Profile,
        /// The checks beyond Admission's minimum, from the table of the collector (AD-688).
        pub validation: Validation,
        /// The linked collector's scope statements. Wire replies carry no live authority.
        #[serde(skip)]
        pub profile_limits: Option<ProfileLimits>,
        /// Live process observations. An archive cannot supply these facts.
        #[serde(skip)]
        pub process_launches: Vec<ProcessLaunch>,
        /// Live HTTP GET observations.
        #[serde(skip)]
        pub http_gets: Vec<HttpGet>,
        /// Live HTTP GET route observations.
        #[serde(skip)]
        pub http_get_routes: Vec<HttpGetRoute>,
        /// Exact call witnesses, checked against the records on both linked and saved replies.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub direct_calls: Option<Vec<DirectCall>>,
        /// Written calls linked to declarations for Explorer, independent of runtime resolution.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub source_call_candidates: Vec<SourceCallCandidate>,
        /// What the producer could not state. Evidence, never a verdict (AD-4421). `None` means
        /// that the producer does not record limitations, so an empty list is a recorded absence
        /// and `None` is not. A wire reply carries none.
        #[serde(skip)]
        pub limitations: Option<Vec<Limitation>>,
        /// The producer's scope statement. A saved statement is not live authority.
        #[serde(default, skip_serializing, deserialize_with = "crate::nullable::present")]
        pub scope_premise: Option<String>,
        /// Paths intentionally excluded from the linked collector's source scope.
        #[serde(skip)]
        pub excluded_sources: Vec<ExcludedSource>,
        /// Namespace package names found by the linked resolver.
        #[serde(skip)]
        pub namespace_packages: Vec<String>,
        /// Files that the linked collector assigns to another module (AD-468).
        #[serde(skip)]
        pub owned_files: Vec<OwnedFile>,
        /// Observed page loads (AD-2460).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub page_loads: Option<Vec<PageLoad>>,
        /// Compiler-resolved written sites. A saved inventory is an untrusted observation.
        #[serde(default, skip_serializing, deserialize_with = "crate::nullable::present")]
        pub written_sites: Option<WrittenSites>,
        /// Compiler-observed indirect calls. An archive carries a claim about these calls.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub indirect_calls: Option<IndirectCalls>,
        /// The adapter that wrote the reply.
        pub adapter: Adapter,
        /// The runtime that ran the adapter.
        pub runtime: Runtime,
        /// The source that the reply covers.
        pub source: Source,
        /// What the collector reads.
        pub capabilities: Capabilities,
        /// The inputs that the scan digests.
        pub inputs: Vec<Input>,
        /// The facts of the files.
        pub files: Vec<FileFact>,
        /// The resolved targets of the imports.
        pub imports: Vec<Target>,
        /// The sections with their records.
        pub sections: Vec<Section>,
        /// How much of the scope the collection read.
        pub coverage: Coverage,
        /// The evidence records that the facts cite.
        pub evidence: Vec<Evidence>,
        /// Reserved; always empty.
        pub uncertain_reexports: NoEntries,
        /// Reserved; always empty.
        pub type_shapes: NoEntries,
        /// Reserved state of the Python collector.
        pub state: State,
        /// Reserved; always empty.
        pub candidate_evidence: NoEntries,
        /// Reserved; always empty.
        pub provider_bindings: NoEntries,
    }
}

// Keep declaration order for serde to write the same sorted keys as the Python reply.
object! {
    /// The adapter that wrote the reply.
    #[derive(JsonSchema)]
    pub struct Adapter {
        /// The digest of the code of the adapter.
        pub code_digest: String,
        /// The name as written.
        pub name: String,
        /// The version of the adapter.
        pub version: String,
    }
}

/// The runtime that made the reply: its name, version and requirement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Runtime {
    /// The name as written.
    pub name: String,
    /// The version requirement that the project declares for the runtime.
    pub required: Option<String>,
    /// Whether the requirement is declared and valid.
    pub requirement_state: RequirementState,
    /// The version of the runtime that ran.
    pub version: String,
    /// How the collector selected its target, when this runtime is a target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_source: Option<TargetSource>,
    /// The collector's display text for the selected target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_description: Option<String>,
}

mod target_source;
pub use target_source::TargetSource;
mod limits;
pub use limits::{
    CollectionState, ExcludedSource, LimitSupport, OwnedFile, ProfileLimits, ScopeStates,
};
pub mod validation;
pub use validation::Validation;

/// The one runtime whose reply the host accepts a dependency scope proof from.
const SCOPE_PROOF_RUNTIME: &str = "python";

impl Runtime {
    /// True when the host can accept a dependency scope proof of `complete_requires` from a reply
    /// of this runtime (AD-418). The host checks more; `false` means that it accepts none.
    pub fn carries_scope_proof(&self) -> bool {
        self.name == SCOPE_PROOF_RUNTIME
    }
}

/// What the collector declares that it can read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Capabilities {
    /// The construct kinds that the collector reads, with their support.
    pub constructs: Vec<ConstructCapability>,
    /// The resolution features that the collector declares.
    pub resolution_features: Vec<String>,
    /// The sections that the reply holds.
    pub sections: Vec<SectionName>,
}

object! {
    /// The support of one construct kind.
    #[derive(JsonSchema)]
    pub struct ConstructCapability {
        /// The name as written.
        pub name: String,
        /// How completely the collector reads the construct.
        pub status: ConstructSupport,
    }
}

/// The facts of one source file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FileFact {
    /// The id of the record.
    pub id: FactId,
    /// The path of the file, relative to the root.
    pub rel_path: String,
    /// The module that holds it.
    pub module: ModuleName,
    /// The package that holds the file.
    pub package: PackageName,
    /// Where this file can publish a declaration directly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publication: Option<Publication>,
    /// The names that `__all__` lists, in order.
    pub all_exports: Vec<String>,
    /// True when `__all__` is a plain list that the collector reads in full.
    pub all_literal: bool,
    /// True when the file has no version or platform branch that changes its imports.
    pub compatibility_logic_free: bool,
    /// The names that one plain statement binds and nothing rebinds.
    pub stable_bindings: Vec<String>,
    /// The written functions and methods without a record, after the names of their classes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unrecorded_functions: Vec<String>,
    /// True when the file has no code.
    pub blank: bool,
    /// Test scope of the whole file according to its collector, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_test: Option<bool>,
    /// Physical lines in the captured UTF-8 input, independent of any file size rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physical_lines: Option<u64>,
    /// The class inventory flag from an older observation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class_inventory_empty: Option<bool>,
    /// The class factory site from an older observation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class_inventory_site: Option<String>,
    /// The evidence record of the file.
    pub evidence_id: EvidenceId,
}

/// The publication surface that the collector measured for a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Publication {
    /// All public declarations are external.
    PublicItems,
    /// The package entry lists the exports of its directory.
    PackageExports,
    /// The file lists exports for callers that publish this module.
    ModuleExports,
    /// Only a route through another file or an import can expose these items.
    ImportsOnly,
}

/// The typed resolution of one import. `import_id` is the id of its import record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Target {
    /// An import of a module that the scan holds.
    Local {
        /// The id of the import record that the target resolves.
        import_id: FactId,
        /// The module that holds it.
        module: ModuleName,
        /// The path of the file of the module.
        file: String,
        /// The file that the module runs from, when it differs from the declaration.
        runtime_file: Option<String>,
        /// The file that declares the types of the module.
        declaration_file: Option<String>,
    },
    /// An import of an installed package.
    External {
        /// The id of the import record that the target resolves.
        import_id: FactId,
        /// The package that the import reaches.
        package: PackageName,
    },
    /// An import of a builtin module.
    Builtin {
        /// The id of the import record that the target resolves.
        import_id: FactId,
        /// The name as written.
        name: String,
    },
    /// An import that no rule resolves.
    Unresolved {
        /// The id of the import record that the target resolves.
        import_id: FactId,
        /// The text of the import as written.
        specifier: String,
        /// Why the collector does not prove it.
        reason: String,
    },
}

impl Target {
    /// The id of the import record that this target belongs to.
    pub fn import_id(&self) -> &FactId {
        match self {
            Target::Local { import_id, .. }
            | Target::External { import_id, .. }
            | Target::Builtin { import_id, .. }
            | Target::Unresolved { import_id, .. } => import_id,
        }
    }
}

/// The state facts of the Python collector. Only an empty state is read yet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct State {
    /// Reserved for classes that only the Python collector writes; always empty.
    pub classes: NoEntries,
    /// Reserved for functions that only the Python collector writes; always empty.
    pub functions: NoEntries,
}

/// The producer of a collector reply: its profile, its adapter and its runtime.
#[derive(Clone, Debug, PartialEq)]
pub struct Provenance {
    /// The profile of the analyzer.
    pub profile: Profile,
    /// The adapter that wrote the reply.
    pub adapter: Adapter,
    /// The runtime that ran the adapter.
    pub runtime: Runtime,
}

impl Provenance {
    /// Record the Cargo version only when the scan observed one.
    #[must_use]
    pub fn with_cargo_metadata(mut self, metadata: &crate::cargo::CargoMetadataState) -> Self {
        if let crate::cargo::CargoMetadataState::Available(snapshot) = metadata {
            if let Some(version) = &snapshot.cargo_version {
                self.runtime.target_description = Some(version.clone());
            }
        }
        self
    }

    /// The provenance of a native collector that is written in Rust. The build script gives the
    /// version, the digest and the compiler; `rust_version` is the minimum of the crate.
    pub fn native(
        profile: Profile,
        (adapter_version, code_digest): (&str, &str),
        (runtime_version, rust_version): (&str, &str),
    ) -> Self {
        Self {
            profile,
            adapter: Adapter {
                code_digest: code_digest.to_owned(),
                name: profile.as_str().to_owned(),
                version: adapter_version.to_owned(),
            },
            runtime: Runtime {
                name: "rust".to_owned(),
                required: Some(format!(">={rust_version}")),
                requirement_state: RequirementState::Declared,
                version: runtime_version.to_owned(),
                target_source: None,
                target_description: None,
            },
        }
    }
}

/// `collect.py`: SHA-256 of the compact JSON input listing, in the given order.
pub fn source_digest(inputs: &[Input]) -> String {
    let rows: Vec<String> = inputs
        .iter()
        .map(|input| {
            format!(
                "{{\"path\":{},\"digest\":{},\"role\":{}}}",
                Value::from(input.path.as_str()),
                Value::from(input.digest.as_str()),
                Value::from(input.role.as_str()),
            )
        })
        .collect();
    sha256_hex(format!("[{}]", rows.join(",")).as_bytes())
}

#[path = "envelope_cycle.rs"]
pub(crate) mod cycle;

// The constructors of the envelope types; a child module that uses this one, never the reverse.
#[path = "envelope_build.rs"]
mod build;

#[cfg(test)]
#[path = "../tests/unit/envelope_tests.rs"]
mod tests;

/// The test features of a linked collector, refused by `archkeel-runner` (AD-406).
pub const fn test_features(dump: bool) -> &'static [&'static str] {
    match dump {
        true => &["dump"],
        false => &[],
    }
}

/// Why a linked collector could not submit a reply. Only an explicit project
/// diagnostic can leave independent siblings usable in automatic Discovery.
#[derive(Debug)]
pub enum CollectorFailure {
    /// Unsupported or invalid project settings.
    Project(String),
    /// Unknown errors, input changes and inconsistent evidence fail the run.
    Invalid(String),
}

impl From<String> for CollectorFailure {
    fn from(reason: String) -> Self {
        Self::Invalid(reason)
    }
}

impl std::fmt::Display for CollectorFailure {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Project(reason) | Self::Invalid(reason) => out.write_str(reason),
        }
    }
}

impl std::error::Error for CollectorFailure {}
