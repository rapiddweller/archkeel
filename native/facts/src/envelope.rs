// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT
//! The closed envelope of a protocol 11 reply (AD-346).
use crate::door::WrittenSites;
pub use crate::envelope_vocab::{
    ConstructSupport, Profile, ProtocolVersion, RequirementState, Role, SectionName,
};
use crate::identity::sha256_hex;
use crate::ids::{EvidenceId, FactId, ModuleName, PackageName};
use crate::indirect_calls::IndirectCalls;
use crate::measures::FileMeasures;
use crate::page_load::PageLoad;
use crate::record::Record;
use crate::sections::{GapFact, Section};
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod no_entries;
pub use no_entries::NoEntries;

pub use crate::nested::{DirectCall, SourceCallCandidate};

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

/// Protocol 12 writes a saved observation, not a linked producer.
#[derive(Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SavedReply<'a> {
    /// The saved reply version.
    #[schemars(extend("const" = "12.0.0"))]
    protocol_version: ProtocolVersion,
    /// Reserved; always empty.
    provider_sources: NoEntries,
    /// The saved facts and their written-site observations.
    facts: SavedFacts<'a>,
}

/// The facts that protocol 12 saves.
#[derive(Serialize, schemars::JsonSchema)]
#[schemars(extend("additionalProperties" = false))]
pub struct SavedFacts<'a> {
    /// The common collector facts.
    #[serde(flatten)]
    pub facts: &'a Facts,
    /// The compiler inventory, when the producer supplied one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "WrittenSites")]
    pub written_sites: &'a Option<WrittenSites>,
    /// The producer's scope statement, when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String")]
    pub scope_premise: &'a Option<String>,
}

impl<'a> SavedReply<'a> {
    /// Save a reply without making its observations live.
    pub fn new(reply: &'a Reply) -> Self {
        Self {
            protocol_version: ProtocolVersion::V12,
            provider_sources: reply.provider_sources,
            facts: SavedFacts {
                facts: &reply.facts,
                written_sites: &reply.facts.written_sites,
                scope_premise: &reply.facts.scope_premise,
            },
        }
    }
}

mod source;
pub use source::{EntityFact, EntityKind, EvidenceFacts, SourceFileFact};

fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

object! {
    /// The facts of a reply.
    #[derive(schemars::JsonSchema)]
    pub struct Facts {
        /// The profile of the analyzer.
        pub profile: Profile,
        /// The checks beyond the store's minimum, from the table of the collector (AD-688).
        pub validation: Validation,
        /// The linked collector's scope statements. Wire replies carry no live authority.
        #[serde(skip)]
        pub profile_limits: Option<ProfileLimits>,
        /// Exact call witnesses, checked against the records on both linked and saved replies.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub direct_calls: Option<Vec<DirectCall>>,
        /// Written calls linked to declarations for Explorer, independent of runtime resolution.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub source_call_candidates: Vec<SourceCallCandidate>,
        /// The producer's scope statement. A saved statement is not live authority.
        #[serde(default, skip_serializing, deserialize_with = "present")]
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
        #[serde(default, skip_serializing, deserialize_with = "present")]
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

/// An excluded file and the module identity the linked collector assigns to its path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExcludedSource {
    /// The repository-relative path.
    pub path: String,
    /// None when the collector cannot name a module for this path.
    pub module: Option<ModuleName>,
}

/// A selected file with no module of its own: its facts belong to `owner` (AD-468).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedFile {
    /// The path of the file, relative to the root.
    pub rel_path: String,
    /// The module that holds it.
    pub module: ModuleName,
    /// The module that owns the facts of the file.
    pub owner: ModuleName,
}

// Keep declaration order for serde to write the same sorted keys as the Python reply.
object! {
    /// The adapter that wrote the reply.
    #[derive(schemars::JsonSchema)]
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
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
pub use limits::{CollectionState, LimitSupport, ProfileLimits, ScopeStates};
pub mod validation;
pub use validation::Validation;

/// The one runtime whose reply the host accepts a dependency scope proof from.
const SCOPE_PROOF_RUNTIME: &str = "python";

impl Runtime {
    /// True when the host can accept a dependency scope proof of `complete_requires` from a
    /// reply of this runtime (`_native_scope_runtime_valid`, AD-418). The host checks more; a
    /// `false` here is enough to say that it accepts none.
    pub fn carries_scope_proof(&self) -> bool {
        self.name == SCOPE_PROOF_RUNTIME
    }
}

/// `dirty` is a Boolean, or the text `unknown` when the host could not read the work tree.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum Dirty {
    /// Whether the tree has uncommitted changes.
    Known(bool),
    /// The tool could not tell.
    Unknown(UnknownDirty),
}

closed! {
    /// The value of `dirty` when the tool cannot tell.
    pub enum UnknownDirty {
        /// The tool could not tell whether the tree is dirty.
        Unknown = "unknown",
    }
}

/// The source that the reply covers: commit, dirty state, scope and digest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// Whether the tree has uncommitted changes.
    pub dirty: Dirty,
    /// The commit that the tree is at.
    pub git_head: String,
    /// The scan roots that the reply covers.
    pub scope: Vec<String>,
    /// The digest of the inputs of the reply.
    pub source_digest: String,
}

/// What the collector declares that it can read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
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
    #[derive(schemars::JsonSchema)]
    pub struct ConstructCapability {
        /// The name as written.
        pub name: String,
        /// How completely the collector reads the construct.
        pub status: ConstructSupport,
    }
}

object! {
    /// One input that the scan digests.
    #[derive(schemars::JsonSchema)]
    pub struct Input {
        /// The digest of the content.
        pub digest: String,
        /// The path of the input.
        pub path: String,
        /// The role of the input.
        pub role: Role,
    }
}

/// The facts of one source file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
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
    /// The names that `__all__` lists, in order.
    pub all_exports: Vec<String>,
    /// True when `__all__` is a plain list that the collector reads in full.
    pub all_literal: bool,
    /// True when the file has no version or platform branch that changes its imports.
    pub compatibility_logic_free: bool,
    /// The names that one plain statement binds and nothing rebinds.
    pub stable_bindings: Vec<String>,
    /// True when the file has no code.
    pub blank: bool,
    /// The class inventory flag from an older observation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class_inventory_empty: Option<bool>,
    /// The class factory site from an older observation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class_inventory_site: Option<String>,
    /// The evidence record of the file.
    pub evidence_id: EvidenceId,
}

/// The typed resolution of one import. `import_id` is the id of its import record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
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
    /// The same target for another import record.
    pub fn with_import_id(&self, id: &str) -> Self {
        let mut copy = self.clone();
        match &mut copy {
            Target::Local { import_id, .. }
            | Target::External { import_id, .. }
            | Target::Builtin { import_id, .. }
            | Target::Unresolved { import_id, .. } => *import_id = FactId::new(id),
        }
        copy
    }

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

/// How much of the scope the collection read, and its gaps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Coverage {
    /// Measured states of the collected streams. An older archive does not state these.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope_states: Option<ScopeStates>,
    /// How many files the collector parsed.
    pub files_parsed: u64,
    /// How many files the collector read.
    pub files_read: u64,
    /// True when the collection covers the whole scope.
    pub full_scope: bool,
    /// The gaps that keep the scope from being complete.
    pub gaps: Vec<Record<GapFact>>,
    /// The per-file counts, when the request asks for them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measures: Option<Vec<FileMeasures>>,
    /// The paths of the files that the scan selected.
    pub selected_files: Vec<String>,
}

/// One place in a source file that a fact cites.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    /// The id of the evidence record.
    pub id: EvidenceId,
    /// The path of the file, relative to the root.
    pub file: String,
    /// The line of the place, counted from 1.
    pub line: i64,
    /// The last line of the place.
    pub end_line: i64,
    /// The column of the place.
    pub column: i64,
    /// The text at the place.
    pub excerpt: String,
}

/// The state facts of the Python collector. Only an empty state is read yet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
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
#[path = "envelope_tests.rs"]
mod tests;

/// The test features of a linked collector, refused by `archkeel-collect` (AD-406).
pub const fn test_features(dump: bool) -> &'static [&'static str] {
    match dump {
        true => &["dump"],
        false => &[],
    }
}
