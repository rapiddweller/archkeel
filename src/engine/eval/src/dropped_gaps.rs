// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The rules that a dropped pair gap can change (AD-418).
//!
//! The drop rule (`pair_gaps.rs`, `check/pair_gaps.py`) drops a gap `a -> b` only when both ends
//! have one owner, the owners are one component or `a`'s owner requires `b`'s owner with an entry
//! without `through`, no rule names an end by its selector text, and the edge closes no cycle of
//! an active cycle level. The reference engine then forgets the gap. The core does not: the drop
//! rule reads selector texts, not the sides of a rule (review B1 of #1084), so a whole-component
//! side can still read the edge. A dropped gap holds each rule whose reading it can change, by
//! the readings of AD-384 point 5. The drop rule proves two readings:
//!
//! - `no_component_cycles`: the drop rule keeps each gap whose target reaches its source in the
//!   graph of the known imports plus every pair gap, at module level when the contract has a
//!   module cycle rule and at component level when it has another one. The cycle rows read the
//!   same imports (`cycles.rs`, `component_cycles.rs`). An edge whose target cannot reach its
//!   source makes no cycle and joins no two members of one cycle, so no cycle and no cited import
//!   changes. One component adds no component edge (`component_cycles.rs` skips a pair with one
//!   owner).
//!
//! The proof needs both ends to be modules of the reply: an end that the scan did not see can
//! have imports that no reach saw, so such a gap can hold a rule that reads edges.
//!
//! Every other kind reads as for a kept gap: a dropped gap holds a `forbidden_dependency` rule
//! when its ends lie on the sides, which the drop rule does not check.

use archkeel_contract::Rule;

use crate::pair_reads::{intersects, Reads};
use archkeel_model::{Model, PairGap};

/// True when the dropped gap can change what the rule reads. A free function, not a method:
/// the collector cannot place a method of an `impl` block of another file (AD-357).
pub(crate) fn holds(model: &Model, gap: &PairGap, rule: &Rule, reading: &Reads<'_>) -> bool {
    match rule {
        Rule::CompleteRequires(_) => !crate::requires::pair_permitted(model, gap),
        Rule::Limit(_)
        | Rule::ForbiddenDependency(_)
        | Rule::ForbiddenConstruct(_)
        | Rule::ExternalDependencyScope(_)
        | Rule::CompleteAssignment(_)
        | Rule::RootLayout(_)
        | Rule::CompleteExternalScope(_)
        | Rule::LayerOrder(_)
        | Rule::NoComponentCycles(_)
        | Rule::InterfaceBoundary(_)
        | Rule::SiblingIsolation(_)
        | Rule::UnusedPublic(_)
        | Rule::SignatureConformity(_) => intersects(gap, reading),
    }
}

#[cfg(test)]
#[path = "../tests/unit/dropped_gaps_tests.rs"]
mod tests;
