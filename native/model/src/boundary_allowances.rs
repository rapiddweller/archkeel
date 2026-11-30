// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Apply the exact type exceptions of a public signature position (AD-550).

use archkeel_contract::BoundaryAllowance;

use crate::boundary_judge::Leaf;

/// One exception allows one broad leaf at its depth. Ambiguous leaves stay.
/// Return true when an exception names more than syntax reads.
pub(crate) fn apply(
    allowances: &[BoundaryAllowance],
    used: &mut [bool],
    facade: &str,
    position: &str,
    text: &str,
    broad: &mut Vec<Leaf>,
) -> bool {
    let mut unread = false;
    for (index, item) in allowances.iter().enumerate() {
        let same = item.qualified_name() == facade
            && item.position() == position
            && item.annotation() == text;
        if !same {
            continue;
        }
        used[index] = true;
        if !exact(item) {
            unread = true;
            continue;
        }
        let depth = item
            .container_depth()
            .map_or(Some(0), |d| u32::try_from(d).ok());
        let at = broad
            .iter()
            .filter(|leaf| Some(leaf.depth) == depth)
            .count();
        if at == 1 {
            broad.retain(|leaf| Some(leaf.depth) != depth);
        }
    }
    unread
}

/// An exception of the position, its exact text and at most a depth.
fn exact(item: &BoundaryAllowance) -> bool {
    item.field_path().is_empty()
        && item.mapping_depth().is_none()
        && item.alias_body().is_none()
        && item.key_alias_body().is_none()
        && item.literal_mapping_arm().is_none()
        && !item.native_mapping()
}
