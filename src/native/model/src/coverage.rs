// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the reply itself names as not seen (slices S1 and S2).
//!
//! This is the other side of the scope proof: not the proof that a run saw its whole scope (S4
//! makes `ScopeComplete`), but a fact that it did not. A fact of this kind can only turn a rule
//! into UNKNOWN, never into PASS, so it is safe before S4.
//!
//! Reference engine: `check/evaluation/evaluate.py` `coverage_payload` (status FAIL when `failures` or
//! `not paths`), `ir/coverage.py` `observation_complete`, and `check/pair_gaps.py`
//! `drop_allowed_pair_gaps`, which can drop a gap with a `source_module` and a different
//! `module` before the evaluation. Such a gap is not a certain fact here, so it is not counted.
//!
//! Slice S2 adds the unresolved imports that no collector gap names (`evaluate_source` appends an
//! `unknown_import_failure` for each). A gap that the contract can drop still names its site
//! here, so this count is never larger than the count of the reference engine.

use archkeel_facts::data::GapData;
use archkeel_facts::envelope::Coverage;
use archkeel_facts::GapFact;

/// Why the reply proves that the scope of a run is not complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Incomplete {
    /// The collector selected no source file.
    NoSourceFiles,
    /// The collector reports gaps, and some of them leave the whole scope unknown. Both numbers
    /// come from the one class of each gap (`gap_class::classes`).
    CoverageGaps {
        /// The gaps that leave the whole scope unknown: no contract can drop one, and none
        /// states an effect (AD-564).
        whole: usize,
        /// Each coverage gap of the reply: the gaps that the report lists (`gaps::coverage_gaps`).
        reported: usize,
    },
    /// Imports that the collector cannot resolve and that no gap names (their number).
    UnknownImports(usize),
}

/// The incompleteness that the coverage of a reply proves, if any. `whole` is the number of the
/// gaps that leave the whole scope unknown (`gap_class::Class::Whole`): no contract can drop
/// one, and none states an effect (AD-564).
pub(crate) fn incomplete(
    coverage: &Coverage,
    whole: usize,
    unknown_imports: usize,
) -> Vec<Incomplete> {
    let mut holds = Vec::new();
    if coverage.selected_files.is_empty() {
        holds.push(Incomplete::NoSourceFiles);
    }
    if whole > 0 {
        let reported = coverage.gaps.len();
        holds.push(Incomplete::CoverageGaps { whole, reported });
    }
    if unknown_imports > 0 {
        holds.push(Incomplete::UnknownImports(unknown_imports));
    }
    holds
}

/// True for a gap that names two different modules.
pub(crate) fn is_pair(data: &GapData) -> bool {
    match (&data.source_module, &data.module) {
        (Some(source), Some(module)) => source != module,
        _ => false,
    }
}

pub(crate) fn data_of(gap: &GapFact) -> &GapData {
    match gap {
        GapFact::CollectionGap(data)
        | GapFact::SourceResolutionGap(data)
        | GapFact::DynamicImportLimit(data)
        | GapFact::PrivateAttributeAccessLimit(data)
        | GapFact::ExceptionGap { data, .. } => data,
    }
}

/// Why a module pair holds an `interface_boundary` rule (#2086): the form of the gap or site.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PairOrigin {
    /// A module of the pair is not a module of the reply.
    UnobservedModule,
    /// An unresolved internal dispatch: a method call whose callee the collector does not name.
    Dispatch,
    /// A gap that is no internal dispatch and not only about executing an impl.
    NotExecutionOnly,
    /// The gap is only about executing an impl, but a module of the pair has no single owner.
    UnownedEnd,
    /// A named import across components whose publication is not proven.
    NamedSite,
}

impl PairOrigin {
    /// The word of the origin in the frame.
    pub fn word(self) -> &'static str {
        match self {
            Self::UnobservedModule => "unobserved_module",
            Self::Dispatch => "dispatch",
            Self::NotExecutionOnly => "not_execution_only",
            Self::UnownedEnd => "unowned_end",
            Self::NamedSite => "named_site",
        }
    }
}
