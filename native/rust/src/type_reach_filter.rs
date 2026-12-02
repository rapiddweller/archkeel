// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Compiler-selected calls that agree across configurations.

// Consumer: `Builder::compiler_edges` of `declared.rs` (AD-1047).

use crate::type_reach_facts::Facts;
use crate::type_reach_fold::Reach;
use std::collections::BTreeSet;

/// Compiler-selected calls and their module bindings for a scan.
pub struct Filter {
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
        Filter { matched }
    }

    /// How many modules of the scan the facts name, over all configurations. Zero means that the facts
    /// are of another scan (another namespace or crate names): no pair can be decided.
    pub fn matched(&self) -> usize {
        self.matched
    }
}
