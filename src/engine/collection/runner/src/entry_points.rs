// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The entry points that the manifests of a scan declare and the file layout shows (#2040,
//! AD-1140). The core reads them for the Explorer only. A manifest that cannot be read is named in
//! `unread`; the list is then unknown, never empty. A language without a reader has no list.

use archkeel_facts::data::entry_points::{EntryBasis, EntryEvidence, EntryKind, EntryPoint};

/// The largest manifest that the scan reads.
pub(crate) const MAX_MANIFEST_BYTES: u64 = 1 << 20;

pub(crate) fn scope(manifest: Option<&str>) -> Option<&str> {
    manifest.and_then(|path| path.rsplit_once('/').map(|(dir, _)| dir))
}

pub(crate) fn declared(
    kind: EntryKind,
    name: &str,
    target: Option<&str>,
    path: &str,
    key: String,
) -> EntryPoint {
    EntryPoint {
        kind,
        basis: EntryBasis::Declared,
        name: name.to_owned(),
        target: target.map(str::to_owned),
        evidence: EntryEvidence {
            path: path.to_owned(),
            key: Some(key),
        },
    }
}

#[cfg(test)]
#[path = "../tests/unit/entry_points_tests.rs"]
mod tests;
