// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Link a rule to the measured windows in its read scope (AD-2260).

use std::collections::BTreeSet;

use archkeel_contract::{Rule, RuleKind};
use archkeel_model::Model;

use crate::gap_effects::{self, effect_window_kinds, WindowKind};
use crate::pair_reads::{intersects, reads, reads_dispatch_windows};
use crate::scope_receipt::{dynamic_imports, pair_in_evidence, reads_dynamic_imports};

/// Possible window links of a rule kind, before a concrete rule and scan narrow them.
pub fn rule_window_kinds(kind: RuleKind) -> Vec<WindowKind> {
    let pairs = reads_dispatch_windows(kind).then_some(WindowKind::PairDispatch);
    let dynamic = reads_dynamic_imports(kind).then_some(WindowKind::DynamicImport);
    pairs
        .into_iter()
        .chain(dynamic)
        .chain(effect_window_kinds(kind))
        .collect()
}

/// Each window that intersects a rule's read set.
pub(crate) fn rule_windows(model: &Model, rule: &Rule) -> Vec<String> {
    let graph = model.graph();
    if graph.windows().is_empty() || matches!(rule, Rule::Limit(_)) {
        return Vec::new();
    }
    let evidence = crate::limits::rule_evidence(model, rule);
    let reading = reads(rule, model);
    let pair_ids = model
        .pairs()
        .iter()
        .filter(|gap| pair_in_evidence(model, &evidence, gap) && intersects(gap, &reading))
        .map(|gap| gap.id());
    let declared = gap_effects::assumed(model, rule)
        .into_iter()
        .map(|reach| reach.gap.as_str());
    gap_effects::window_ids(model, rule)
        .chain(declared)
        .chain(pair_ids)
        .chain(dynamic_imports(model, rule))
        .filter(|id| graph.windows().contains_key(*id))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
#[path = "../tests/unit/window_effects_tests.rs"]
mod tests;
