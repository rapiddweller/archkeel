// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Names and refusal text for sections requested by the test harness.

/// One compared section of `architecture.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    /// `metrics`
    Metrics,
    /// `declarations`
    Declarations,
    /// `scope_observations`
    ScopeObservations,
    /// `packages`
    Packages,
    /// `modules`
    Modules,
    /// `symbols`
    Symbols,
    /// `imports`
    Imports,
    /// `dependency_edges`
    DependencyEdges,
    /// `path_observations`
    PathObservations,
    /// `cycles`
    Cycles,
    /// `calls`
    Calls,
    /// `references`
    References,
    /// `bindings`
    Bindings,
    /// `typing_signals`
    TypingSignals,
    /// `constructs`
    Constructs,
    /// `contexts`
    Contexts,
    /// `context_evidence`
    ContextEvidence,
    /// `violations`
    Violations,
    /// `unknowns`
    Unknowns,
    /// `evidence`
    Evidence,
}

impl Section {
    /// Every section, in the order of the schema.
    pub const ALL: &'static [Section] = &[
        Section::Metrics,
        Section::Declarations,
        Section::ScopeObservations,
        Section::Packages,
        Section::Modules,
        Section::Symbols,
        Section::Imports,
        Section::DependencyEdges,
        Section::PathObservations,
        Section::Cycles,
        Section::Calls,
        Section::References,
        Section::Bindings,
        Section::TypingSignals,
        Section::Constructs,
        Section::Contexts,
        Section::ContextEvidence,
        Section::Violations,
        Section::Unknowns,
        Section::Evidence,
    ];

    /// The name of the section in `architecture.json`.
    pub fn name(self) -> &'static str {
        match self {
            Section::Metrics => "metrics",
            Section::Declarations => "declarations",
            Section::ScopeObservations => "scope_observations",
            Section::Packages => "packages",
            Section::Modules => "modules",
            Section::Symbols => "symbols",
            Section::Imports => "imports",
            Section::DependencyEdges => "dependency_edges",
            Section::PathObservations => "path_observations",
            Section::Cycles => "cycles",
            Section::Calls => "calls",
            Section::References => "references",
            Section::Bindings => "bindings",
            Section::TypingSignals => "typing_signals",
            Section::Constructs => "constructs",
            Section::Contexts => "contexts",
            Section::ContextEvidence => "context_evidence",
            Section::Violations => "violations",
            Section::Unknowns => "unknowns",
            Section::Evidence => "evidence",
        }
    }

    /// True for a section derived from the topology graph.
    pub fn is_topology(self) -> bool {
        matches!(
            self,
            Self::DependencyEdges | Self::Modules | Self::Packages | Self::Cycles
        )
    }

    /// The reason text for a requested section that has no rows.
    pub fn unavailable(self) -> String {
        let why = match self {
            Section::Metrics => "slice S10 ports it",
            Section::Declarations => "no slice owns it yet; its module targets need the language of the shell and its public API types the symbols",
            Section::ScopeObservations => "no slice owns it yet; it holds the component scopes and the receipt of each rule of every family",
            Section::PathObservations => "no slice owns it yet; it holds the declared paths of the contract over the package edges",
            Section::Symbols
            | Section::Calls
            | Section::References
            | Section::Bindings
            | Section::TypingSignals
            | Section::Constructs
            | Section::Evidence
            | Section::Imports => "the store writes it; the core does not yet",
            Section::Packages | Section::Modules | Section::DependencyEdges | Section::Cycles => "slice S3 ports it",
            Section::Contexts | Section::ContextEvidence => "slice S15 ports it",
            Section::Violations | Section::Unknowns => "the slice of each rule family ports it",
        };
        format!("unsupported: section {}: {why}", self.name())
    }

    /// The section of a name, or `None` for a name outside the schema.
    pub fn of_name(name: &str) -> Option<Section> {
        Section::ALL
            .iter()
            .copied()
            .find(|section| section.name() == name)
    }
}

#[cfg(test)]
mod tests {
    use super::Section;

    #[test]
    fn each_section_name_selects_only_that_section() {
        for &section in Section::ALL {
            assert_eq!(Section::of_name(section.name()), Some(section));
        }
        assert_eq!(Section::of_name("transitive_paths"), None);
    }
}
