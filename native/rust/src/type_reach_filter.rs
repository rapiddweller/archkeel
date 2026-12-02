// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Compiler-selected calls that agree across configurations.

// Consumer: `Builder::compiler_edges` of `declared.rs` (AD-1047).

use crate::type_reach_facts::{Facts, Operand, SelectedFacts};
use crate::type_reach_fold::Reach;
use std::collections::{BTreeMap, BTreeSet};

/// One selected call with scan module names and evidence agreed by the builds.
pub(crate) struct SelectedCall<'a> {
    pub(crate) from: &'a str,
    pub(crate) to: &'a str,
    pub(crate) imp: &'a str,
    pub(crate) file: &'a str,
    pub(crate) impl_file: &'a str,
    pub(crate) line: i64,
    pub(crate) column: i64,
    operand: Option<&'a Operand>,
}

impl SelectedCall<'_> {
    pub(crate) fn operands(&self) -> impl Iterator<Item = &Operand> {
        self.operand.into_iter()
    }
}

/// Compiler-selected calls and their module bindings for a scan.
pub struct Filter {
    models: Vec<Reach>,
    matched: usize,
}

impl Filter {
    /// The reason of the scan-wide gap when the facts name no module of the scan.
    pub fn no_module() -> &'static str {
        "The compiler type-reach facts name no module of this scan: the namespace or the crate names differ. Each trait-impl, destructor and receiver gap stays (AD-1047)."
    }
    /// One model for each configuration; `ordinary` names the non-binary modules of the scan.
    pub fn new(
        facts: &[Facts],
        ordinary: &BTreeSet<String>,
        exclude_tests: bool,
        binary_owner: impl Fn(&str, &str, Option<&str>) -> Result<String, Vec<String>>,
    ) -> Filter {
        let models: Vec<Reach> = facts
            .iter()
            .map(|f| Reach::new(f, ordinary, exclude_tests, &binary_owner))
            .collect();
        let matched = models.iter().map(Reach::matched).sum();
        Filter { models, matched }
    }

    /// How many modules of the scan the facts name, over all configurations. Zero means that the facts
    /// are of another scan (another namespace or crate names): no pair can be decided.
    pub fn matched(&self) -> usize {
        self.matched
    }

    /// The calls that the compiler resolved to an impl in another scan module, in every
    /// configuration of the matrix. Two edges that a rule combines (a cycle) must come from one configuration,
    /// and an edge does not say which. A site that one configuration lacks stays a gap (AD-1136).
    pub(crate) fn selected_calls(&self) -> impl Iterator<Item = SelectedCall<'_>> {
        fn key(site: &SelectedFacts) -> (&str, &str, i64, i64) {
            (&site.from, &site.file, site.line, site.column)
        }
        let sites: Vec<BTreeMap<_, Vec<_>>> = self
            .models
            .iter()
            .map(|model| {
                let mut sites = BTreeMap::<_, Vec<_>>::new();
                for site in model.selected() {
                    sites.entry(key(site)).or_default().push(site);
                }
                sites
            })
            .collect();
        let mut seen = BTreeSet::new();
        self.models
            .first()
            .into_iter()
            .flat_map(Reach::selected)
            .filter_map(move |site| {
                let at = key(site);
                let same_callee = |other: &&SelectedFacts| {
                    other.to == site.to
                        && other.imp == site.imp
                        && other.impl_file == site.impl_file
                };
                let mut agreed = true;
                for model in &sites {
                    let receipts = model
                        .get(&at)
                        .filter(|receipts| receipts.iter().any(same_callee))?;
                    agreed &= receipts
                        .iter()
                        .all(|other| same_callee(other) && other.operand == site.operand);
                }
                if !seen.insert((at, &site.to, &site.imp, &site.impl_file)) {
                    return None;
                }
                Some(SelectedCall {
                    from: &site.from,
                    to: &site.to,
                    imp: &site.imp,
                    file: &site.file,
                    impl_file: &site.impl_file,
                    line: site.line,
                    column: site.column,
                    operand: site.operand.as_ref().filter(|_| agreed),
                })
            })
    }
}
