// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The crate-level unit tests of Eval: each module checks behaviour across several Eval modules through
//! the crate root. The crate root attaches this suite once.

mod conformity;
mod construct_replay_tests;
mod construct_selection_tests;
mod construct_tests;
mod coverage_matrix_tests;
mod coverage_tests;
mod cycle_receipt_tests;
mod direction_scope_tests;
mod drop_rule_tests;
mod dropped_gap_tests;
mod evidence_scope_p0_tests;
mod excluded_subjects_tests;
mod gap_effect_tests;
mod graph_tests;
mod join_tests;
mod joined_authority_tests;
mod layout_citation_tests;
mod namespace_tests;
mod profile_limit_tests;
mod receipt_tests;
mod scope_tests;
mod scoped_requires_tests;
mod trojan_horse_reach_tests;
mod written_doors_soundness_tests;
