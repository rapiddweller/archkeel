// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::IndirectCalls;

/// AD-3415 removed `external_sites`. An archive that an earlier core wrote still reads: serde skips the
/// field (the type does not deny unknown fields). The new shape lacks it, so an earlier core that
/// requires the field cannot read a new archive (see the PR text).
#[test]
fn an_inventory_with_the_removed_external_sites_field_still_reads() {
    let old = r#"{"complete":true,"milliseconds":5,"sites":[],"external_sites":56}"#;
    let calls: IndirectCalls = serde_json::from_str(old).unwrap();
    assert!(calls.complete && calls.sites.is_empty());
    let new = serde_json::to_string(&calls).unwrap();
    assert!(!new.contains("external_sites"), "{new}");
}
