// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The constructors of the envelope types that a collector calls. The Python-shaped fields that
//! the native collectors never set are written empty.

use serde_json::Value;

use super::{
    source_digest, Adapter, Capabilities, ConstructCapability, ConstructSupport, Coverage, Dirty,
    Evidence, FileFact, Input, Profile, Provenance, RequirementState, Runtime, SectionName, Source,
    Target,
};
use crate::identity::{evidence_id, package_of, stable_id, Part};
use crate::ids::{EvidenceId, FactId, ModuleName, PackageName};
use crate::record::Record;
use crate::sections::GapFact;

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

impl Target {
    /// The target of an import of a module that the scan holds, run from its own file.
    pub fn local(import_id: &str, module: &str, file: &str) -> Self {
        Target::Local {
            import_id: FactId::new(import_id),
            module: ModuleName::new(module),
            file: file.to_owned(),
            runtime_file: Some(file.to_owned()),
            declaration_file: None,
        }
    }
}

impl FileFact {
    /// The file fact of a module: the id and the package come from the module identity.
    pub fn of(
        (rel_path, module): (&str, &str),
        blank: bool,
        is_test: Option<bool>,
        evidence_id: String,
        publication: super::Publication,
    ) -> Self {
        Self {
            id: FactId::new(stable_id("FILE", &[Part::Text(module)])),
            rel_path: rel_path.to_owned(),
            module: ModuleName::new(module),
            package: PackageName::new(package_of(module)),
            publication: Some(publication),
            all_exports: Vec::new(),
            all_literal: false,
            compatibility_logic_free: false,
            stable_bindings: Vec::new(),
            unrecorded_functions: Vec::new(),
            blank,
            is_test,
            physical_lines: None,
            class_inventory_empty: None,
            class_inventory_site: None,
            evidence_id: EvidenceId::new(evidence_id),
        }
    }
}

impl Evidence {
    /// The evidence of one source location, with the text of its first line.
    pub fn at(file: &str, line: i64, end_line: i64, column: i64, excerpt: &str) -> Self {
        Self {
            id: EvidenceId::new(evidence_id(file, line, end_line, column)),
            file: file.to_owned(),
            line,
            end_line,
            column,
            excerpt: excerpt.to_owned(),
        }
    }
}

impl Source {
    /// Whether the collector's scope labels cover the ordered scan roots exactly.
    pub fn matches_labels(roots: &[String], labels: &[String]) -> bool {
        roots.len() == labels.len()
            && roots.iter().zip(labels).all(|(root, label)| {
                !root.is_empty()
                    && !root.contains(['\0', '*'])
                    && (label == root || label.strip_suffix("/**") == Some(root.as_str()))
            })
    }

    /// The source of a request. `dirty` is the Boolean or the text `unknown` of the request.
    pub fn of(
        (git_head, dirty): (&str, &Value),
        scope: &[String],
        inputs: &[Input],
    ) -> Result<Self, String> {
        let dirty = Dirty::deserialize_value(dirty)?;
        Ok(Self {
            dirty,
            git_head: git_head.to_owned(),
            scope: scope.to_vec(),
            source_digest: source_digest(inputs),
        })
    }
}

impl Dirty {
    fn deserialize_value(value: &Value) -> Result<Self, String> {
        serde_json::from_value(value.clone())
            .map_err(|_| "dirty must be a boolean or unknown".to_owned())
    }
}

impl Capabilities {
    /// True when a declared feature supplies the names of imported symbols.
    pub fn writes_import_symbols(&self) -> bool {
        self.resolution_features
            .iter()
            .filter_map(|feature| super::ResolutionFeature::parse(feature))
            .any(super::ResolutionFeature::writes_import_symbols)
    }

    /// The capabilities of a collector that names its sections and constructs by their texts.
    pub fn of(
        sections: &[&str],
        features: &[&str],
        constructs: &[(&str, &str)],
    ) -> Result<Self, String> {
        let sections = sections
            .iter()
            .map(|name| SectionName::parse(name).ok_or_else(|| format!("unknown section {name}")))
            .collect::<Result<_, _>>()?;
        let constructs = constructs
            .iter()
            .map(|(name, status)| {
                let status = parse_support(status)
                    .ok_or_else(|| format!("unknown construct status {status}"))?;
                Ok(ConstructCapability {
                    name: (*name).to_owned(),
                    status,
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(Self {
            constructs,
            resolution_features: features.iter().map(|text| (*text).to_owned()).collect(),
            sections,
        })
    }
}

fn parse_support(text: &str) -> Option<ConstructSupport> {
    ConstructSupport::ALL
        .iter()
        .copied()
        .find(|support| support.as_str() == text)
}

impl Coverage {
    /// The one rule of `full_scope` (AD-751): a collection covers the whole scope when no gap keeps
    /// it from being complete and no selected file is left unparsed without a gap. Each collector
    /// takes the flag from here.
    pub fn is_full(gaps: usize, unparsed: usize) -> bool {
        gaps == 0 && unparsed == 0
    }

    /// The coverage of a collection. It covers the full scope by the rule of `is_full`.
    pub fn of(
        (files_read, files_parsed): (usize, usize),
        selected_files: Vec<String>,
        gaps: Vec<Record<GapFact>>,
    ) -> Self {
        Self {
            scope_states: None,
            files_parsed: files_parsed as u64,
            files_read: files_read as u64,
            full_scope: files_read == files_parsed
                && Self::is_full(gaps.len(), selected_files.len().abs_diff(files_parsed)),
            gaps,
            measures: None,
            selected_files,
            source_call_limitations: Vec::new(),
        }
    }
}
