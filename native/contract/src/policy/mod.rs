// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The contract policy that spans more than one contract file (AD-366, epic #880).
//!
//! The walk checks each mount from supplied bytes or a bounded reader (AD-2621).
//! It returns the whole tree or no tree. An amendment binds the comparison digest.

mod clip;
mod directory_tree;
mod heads;
mod issue;
pub(crate) mod reference;
mod revision;
mod scope;
mod tree;
mod tree_reader;

#[cfg(test)]
mod tree_limit_tests;
#[cfg(test)]
mod tree_tests;

pub use crate::node::NODE_FILE;
pub use clip::{clip_inside, Clipped};
pub use directory_tree::assemble_directory_tree;
pub use issue::{IssueKind, SourceProblem, TreeError, TreeIssue};
pub use revision::ContractRevision;
pub use scope::provenance_paths;
pub use tree::{assemble_tree, assemble_tree_from, ContractTree, InsideMount};
pub use tree_reader::{ReadFailure, TreeReader};
