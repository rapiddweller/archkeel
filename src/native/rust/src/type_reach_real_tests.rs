// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Verify the facts produced by `make rustc-facts-e2e`.

use super::{read_receipts, CompilerReceipts};
use archkeel_facts::identity::sha256_hex;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn out(name: &str) -> PathBuf {
    let dir = std::env::var("ARCHKEEL_E2E_OUT")
        .expect("set ARCHKEEL_E2E_OUT; run `make rustc-facts-e2e`");
    Path::new(&dir).join(name)
}

fn scan_rust_files(root: &Path, dir: &Path, found: &mut BTreeMap<String, String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if path.is_dir() && name != "target" && !name.starts_with('.') {
            scan_rust_files(root, &path, found);
        } else if name.ends_with(".rs") {
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            found.insert(relative, sha256_hex(&std::fs::read(&path).unwrap()));
        }
    }
}

#[test]
#[ignore = "reads the facts of `make rustc-facts-e2e`"]
fn the_reader_verifies_the_facts_of_the_native_workspace() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap();
    let mut scanned = BTreeMap::new();
    scan_rust_files(&root, &root.join("src/native"), &mut scanned);
    let receipts: CompilerReceipts =
        serde_json::from_slice(&std::fs::read(out("native.json")).unwrap()).unwrap();
    let facts = read_receipts(&receipts, &[], &scanned, false, false)
        .unwrap()
        .0;
    assert!(facts
        .iter()
        .map(|fact| fact.configuration.cfg_name())
        .eq(receipts.runs.iter().map(|run| run.config.cfg_name())));
}
