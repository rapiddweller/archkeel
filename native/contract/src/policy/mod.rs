// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The contract policy that spans more than one contract file (AD-366, epic #880).
//!
//! The walk checks each mount from supplied bytes or a bounded reader (AD-2621).
//! It returns the whole tree or no tree. An amendment binds the comparison digest.

mod baseline;
mod baseline_entries;
mod baseline_unknowns;
mod baseline_value;
mod baseline_write;
mod clip;
mod directory_tree;
mod heads;
mod issue;
mod printable;
pub(crate) mod reference;
mod revision;
mod scope;
mod tree;
mod tree_reader;

#[cfg(test)]
mod baseline_tests;
#[cfg(test)]
mod printable_tests;
#[cfg(test)]
mod tree_limit_tests;
#[cfg(test)]
mod tree_tests;

pub use crate::node::NODE_FILE;
pub use baseline::parse_baseline;
pub use baseline_value::{
    AcceptedUnknown, BaselineBudget, BaselineError, BaselineFingerprint, BaselineRole,
    BaselineViolation, NameBudgetKind, ValidationBaseline, MAX_BASELINE_BYTES,
};
pub use baseline_write::{baseline_bytes, budget_word};
pub use clip::{clip_inside, Clipped};
pub use directory_tree::assemble_directory_tree;
pub use issue::{IssueKind, SourceProblem, TreeError, TreeIssue};
pub use revision::ContractRevision;
pub use scope::{declared_budgets, provenance_paths};
pub use tree::{assemble_tree, assemble_tree_from, ContractTree, InsideMount};
pub use tree_reader::{ReadFailure, TreeReader};
