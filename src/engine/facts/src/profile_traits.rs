// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the host and the rules read from the profile of a reply: the layout of its modules, the
//! way it drops a pair gap, the marks of an import target, and the facts of its language.

use crate::envelope::Profile;
use crate::language::{Ecosystem, ImportEvidence, Language};

/// How the modules of a profile lie in the scan roots (`ir/profiles.py`
/// `project_import_closure` and `source_suffix`, `ir/coverage.py` `_package_paths`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// The collector proves the import closure of the project, and the directory of a package
    /// is the parent directory of a file of a direct module (the parent rule).
    ProjectFiles,
    /// The linked scan inventoried direct imports under its file roots, without closure.
    DirectImports,
    /// The reference engine maps the files of the profile by another rule, or proves no closure.
    Other,
}

/// What the host does with a gap between two modules that the contract allows
/// (`check/pair_gaps.py:66` `drop_allowed_pair_gaps`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairGapDrop {
    /// The host drops such a gap before the evaluation.
    Allowed,
    /// The host keeps every pair gap.
    Never,
}

/// How the rules read the target of an import (`evaluate.py` `evaluate_source`, AD-372, AD-450).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetMarks {
    /// An external package target matches a dependency by its package, and a builtin target is
    /// no dependency.
    Typed,
    /// Each resolved target matches a dependency by the scope of its target module, as the
    /// reference engine reads a Python import.
    ByModule,
}

/// Analysis capabilities of a validated reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnalysisCapabilities {
    /// The layout of modules under the scan roots.
    pub layout: Layout,
    /// Whether the collector supplies a closed local package map.
    pub cycle_scope: bool,
    /// The language of the measured declarations.
    pub language: Language,
    /// Whether types and values have separate namespaces.
    pub namespaces: bool,
    /// Whether symbol evidence supports comparison of declared entities (AD-512).
    pub symbol_facts: bool,
    /// Whether the reply can inventory public items.
    pub public_symbols: bool,
    /// Whether public signatures require public types.
    pub signatures_need_public_types: bool,
    /// Whether the reply can state symbol sites.
    pub symbol_sites: bool,
    /// Whether a linked scan can state exact calls.
    pub live_call_facts: bool,
    /// Whether door rules require a compiler written-site inventory.
    pub written_sites_required: bool,
    /// Whether a built-in module has more than one written form (`Language::several_builtin_forms`).
    pub several_builtin_forms: bool,
    /// Whether marker-6 enforces typed attribute access and literal comparisons by default.
    pub construct_defaults: bool,
    /// Whether a use through a module binding gets a separate row.
    pub namespace_uses: bool,
    /// Whether a call-form import record names the module namespace.
    pub import_call_names_namespace: bool,
    /// Whether a partially resolved call with a target names the target of its compiler
    /// signature, so the code index keeps it as a source candidate (AD-4441).
    pub signature_call_candidates: bool,
    /// Whether an item route must state its end explicitly.
    pub explicit_item_route_end: bool,
    /// The policy for an allowed pair gap.
    pub pair_gap_drop: PairGapDrop,
    /// How the model reads the target marks of import records.
    pub target_marks: TargetMarks,
    /// Whether intra-crate parent-to-child re-exports are compile-time namespace facades with no
    /// runtime module initialization (true for Rust, false for Python/TypeScript/Dart).
    pub static_facade_reexports: bool,
}

impl AnalysisCapabilities {
    /// The spelling for messages about the observed code.
    pub fn display_name(&self) -> &'static str {
        self.language.display_name()
    }

    /// The stable identity used in UML references and diagnostics.
    pub fn language_name(&self) -> &'static str {
        self.language.as_str()
    }

    /// The registry or standard library that names a dependency of this profile.
    pub fn ecosystem(&self, standard: bool) -> Ecosystem {
        if standard {
            Ecosystem::Standard(self.language)
        } else {
            Ecosystem::of(self.language)
        }
    }
}

impl crate::envelope::Facts {
    /// The canonical profile identity for the check against the requested scan.
    pub fn profile_name(&self) -> &'static str {
        self.profile.as_str()
    }

    /// Only a linked inventory with both sections can establish empty direct import evidence.
    pub fn analysis_capabilities(&self) -> AnalysisCapabilities {
        let mut analysis = self.profile.analysis_capabilities();
        if analysis.language.imports() == ImportEvidence::DirectModules
            && self.profile_limits.is_some()
            && self
                .sections
                .iter()
                .any(|s| matches!(s, crate::Section::Imports(_)))
            && self
                .sections
                .iter()
                .any(|s| matches!(s, crate::Section::Unknowns(_)))
        {
            analysis.layout = Layout::DirectImports;
        }
        analysis
    }
}

impl Profile {
    fn analysis_capabilities(self) -> AnalysisCapabilities {
        let language = self.language();
        let public_symbols = language.public_symbols();
        AnalysisCapabilities {
            layout: language.layout(),
            cycle_scope: crate::envelope::cycle::proves_cycle_scope(self),
            language,
            namespaces: self.separates_type_namespace(),
            symbol_facts: public_symbols,
            public_symbols,
            signatures_need_public_types: self.signatures_need_public_types(),
            symbol_sites: self.symbol_sites(),
            live_call_facts: matches!(self, Self::Python),
            written_sites_required: language.written_sites_required(),
            several_builtin_forms: language.several_builtin_forms(),
            construct_defaults: language.construct_defaults(),
            namespace_uses: self.namespace_uses_recorded(),
            import_call_names_namespace: matches!(self, Self::TypeScript),
            signature_call_candidates: matches!(self, Self::TypeScript),
            explicit_item_route_end: self == Self::Rust,
            pair_gap_drop: self.pair_gap_drop(),
            target_marks: self.target_marks(),
            static_facade_reexports: self == Self::Rust,
        }
    }

    /// How the rules read the import targets of this profile.
    pub fn target_marks(self) -> TargetMarks {
        match self {
            Profile::TypeScript | Profile::Rust => TargetMarks::Typed,
            Profile::Python | Profile::Dart | Profile::Java | Profile::Kotlin => {
                TargetMarks::ByModule
            }
        }
    }

    /// What the host does with an allowed pair gap of this profile.
    pub fn pair_gap_drop(self) -> PairGapDrop {
        match self {
            Profile::Rust => PairGapDrop::Allowed,
            Profile::TypeScript
            | Profile::Python
            | Profile::Dart
            | Profile::Java
            | Profile::Kotlin => PairGapDrop::Never,
        }
    }

    /// The language name that a UML target entity gives for a fact of this profile (AD-494).
    pub fn language_name(self) -> &'static str {
        self.language().as_str()
    }

    /// True when a name of this profile can be a type and a value at the same time, so a UML
    /// target entity of a type kind never matches a value and the other way (AD-512).
    pub fn separates_type_namespace(self) -> bool {
        self == Self::TypeScript
    }

    /// The name of the language in a message to a person.
    pub fn display_name(self) -> &'static str {
        self.language().display_name()
    }

    /// True when a public signature of this language needs public types (AD-670): a type that a
    /// used public item names in its signature may have to stay public although no other part
    /// names it (Rust `private_interfaces`, TypeScript declaration emit). In Python and Dart the
    /// visibility is a naming convention, so an unused public type can take a leading underscore.
    pub fn signatures_need_public_types(self) -> bool {
        matches!(self, Self::Rust | Self::TypeScript)
    }

    /// True when the collector of this profile also states the sites of the symbols: the calls,
    /// the references and the bases. Without them a relationship of a UML target is a named gap,
    /// and no class has a base receipt (AD-518).
    pub fn symbol_sites(self) -> bool {
        self == Self::Python
    }

    /// True when the collector of this profile writes each use of a name through a binding of a
    /// whole module as an import record of its own (AD-604). A module is no value in Rust: a use
    /// through it is a qualified path, and each qualified path ends as a record or a gap (AD-352).
    /// So an import that names a whole module binds no name of it, and the interface rule judges
    /// the uses. A TypeScript namespace object is a value: a use through it is no record, so its
    /// import stays the one place to judge. Python records a name row for a read through a module
    /// object (`m.name` gives `module:name`, plant in `tests/test_cli_contract_python_door_granularity.py`);
    /// the flag is false because the import of the module object stays a row of its own.
    pub fn namespace_uses_recorded(self) -> bool {
        self == Self::Rust
    }
}

impl Language {
    /// The layout available for structural proof. Python reports a gap when the
    /// path differs from the module (AD-450). Dart adds the namespace (AD-468).
    pub fn layout(self) -> Layout {
        match self {
            Self::TypeScript | Self::Rust | Self::Python | Self::Dart => Layout::ProjectFiles,
            Self::Java | Self::Kotlin => Layout::Other,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/profile_traits_tests.rs"]
mod tests;
