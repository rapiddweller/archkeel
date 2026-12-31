// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Follow a written `use` leaf into a crate.

use super::outcome::Outcome;
use super::state::{Frame, Index};

/// Resolve a member of `at` when `bare` found no module: a single module-level leaf may enter a
/// crate.
pub(super) fn undeclared_or_crate(
    index: &Index<'_>,
    frame: &Frame<'_>,
    at: &str,
    names: &[String],
    origin_crate: Option<usize>,
) -> Option<Result<(String, Vec<String>), Outcome>> {
    let leaves = frame.module_leaves(&names[0], at);
    let [leaf] = leaves.as_slice() else {
        return None;
    };
    index.leaf_crate(frame, &names[0], leaf, &names[1..], origin_crate)
}
