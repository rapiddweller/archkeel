// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Test-only execution counters exposed under the `test-rule-count` feature so the crate root
//! keeps only declared public API items.

use crate::construct_match;

/// Count the declared rules executed on the current thread.
pub fn rule_execution_count() -> usize {
    construct_match::rule_execution_count()
}

/// Count the declared executions of each rule on the current thread in test builds.
pub fn rule_execution_counts() -> std::collections::BTreeMap<String, usize> {
    construct_match::rule_execution_counts()
}

/// Count construct assessments on the current thread in test builds.
pub fn construct_assessment_count() -> usize {
    construct_match::assessment_count()
}
