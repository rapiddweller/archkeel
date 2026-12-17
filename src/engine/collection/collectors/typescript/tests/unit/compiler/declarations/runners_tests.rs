// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn compiler_metadata_rejects_an_unrelated_invalid_dependency() {
    let json = r#"{"devDependencies":{"vitest":"^2.0.0","other":7}}"#;
    let manifest: Manifest = serde_json::from_str(json).unwrap();
    assert!(matches!(
        manifest.dev_dependencies.unwrap().vitest,
        Some(DeclaredVersion::Range(range)) if range == "^2.0.0"
    ));
    let metadata = tsrs_module::packagejson::parse(json).unwrap();
    assert!(metadata.dev_dependencies.get_value().is_none());
}
