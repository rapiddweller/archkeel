// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Apply the exact type exceptions of a public signature position (AD-550).

use crate::boundary_shapes::Leaf;

/// The part of an allowance needed to match a written position.
pub(crate) struct Allowance<'a> {
    pub(crate) facade: &'a str,
    pub(crate) position: &'a str,
    pub(crate) annotation: &'a str,
    pub(crate) depth: Option<u32>,
    pub(crate) exact: bool,
    pub(crate) used: bool,
}

/// One exception allows one broad leaf at its depth. Ambiguous leaves stay.
/// Return true when an exception names more than syntax reads.
pub(crate) fn apply(
    allowances: &mut [Allowance<'_>],
    key: (&str, &str, &str),
    broad: &mut Vec<Leaf>,
) -> bool {
    let mut unread = false;
    for item in allowances {
        if (item.facade, item.position, item.annotation) != key {
            continue;
        }
        item.used = true;
        if !item.exact {
            unread = true;
            continue;
        }
        let at = broad
            .iter()
            .filter(|leaf| Some(leaf.depth) == item.depth)
            .count();
        if at == 1 {
            broad.retain(|leaf| Some(leaf.depth) != item.depth);
        }
    }
    unread
}
