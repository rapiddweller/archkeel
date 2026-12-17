// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn the_next_cargo_pass_checks_current_bytes_against_each_source_claim() {
    let dir = std::env::temp_dir().join(format!("ak-sources-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("input");
    let build = |bytes| serde_json::json!({"files": [["input", sha256_hex(bytes)]]});
    let mut cache = VerificationCache::default();
    std::fs::write(&path, "old").unwrap();
    assert!(cache.matching_sources(&build(b"old"), &dir).is_some());
    assert!(cache.matching_sources(&build(b"new"), &dir).is_none());
    std::fs::write(&path, "new").unwrap();
    cache.clear_sources();
    assert!(cache.matching_sources(&build(b"old"), &dir).is_none());
    assert!(cache.matching_sources(&build(b"new"), &dir).is_some());
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
