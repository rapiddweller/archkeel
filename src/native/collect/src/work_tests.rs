// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use crate::tests::{identity, repository, scan};
use serde_json::json;

// The two limits of AD-420 as the tests state them. A drift of the real limit fails the tests that
// run a scan to the exact byte below and above the cap.
const NESTING_CAP: usize = 512;
const SCAN_BYTES_CAP: u64 = 64 << 20;

#[test]
fn preparation_timing_includes_the_producer() {
    let root = repository("H-typescript");
    let calls = std::cell::Cell::new(0);
    let clock = || {
        calls.set(calls.get() + 1);
        Duration::from_millis(calls.get())
    };
    let scanned = LanguagePrepared::prepare(
        &identity(root.to_str().unwrap()),
        Some(1 << 26),
        Some(&clock),
        false,
    )
    .unwrap()
    .collect(Some(&clock), false)
    .unwrap();
    assert_eq!(scanned.prepared, Duration::from_millis(2));
}

/// The bytes of every input that a reply names: the distinct input that the scan charged.
fn input_bytes(root: &str, reply: &archkeel_facts::envelope::Reply) -> u64 {
    reply
        .facts
        .inputs
        .iter()
        .map(|input| {
            std::fs::metadata(std::path::Path::new(root).join(&input.path))
                .unwrap()
                .len()
        })
        .sum()
}

#[test]
fn a_typescript_corpus_project_below_both_bounds_keeps_byte_equal_reply() {
    let root = repository("H-typescript");
    let scanned = scan(&identity(root.to_str().unwrap()), 1 << 26).unwrap();
    let request = serde_json::to_vec(&scanned.request).unwrap();
    crate::tests::check_typescript_source_facts(&request, scanned.reply.reply());
}

#[test]
fn a_file_just_below_the_byte_cap_keeps_every_fact() {
    let root = repository("H-typescript");
    let prefix = "/*";
    let suffix = "*/\nexport const value = 1;\n";
    let count = archkeel_snapshot::MAX_FILE_BYTES as usize - prefix.len() - suffix.len() - 1;
    let source = format!("{prefix}{}{suffix}", "a".repeat(count));
    assert_eq!(source.len(), archkeel_snapshot::MAX_FILE_BYTES as usize - 1);
    let above = "(".repeat(NESTING_CAP + 1);
    let path = root.join("src/work.ts");
    std::fs::write(&path, &source).unwrap();
    let scanned = scan(&identity(root.to_str().unwrap()), 1 << 26).unwrap();
    let request = serde_json::to_vec(&scanned.request).unwrap();
    crate::tests::check_typescript_source_facts(&request, scanned.reply.reply());
    std::fs::write(path, above).unwrap();
    let refusal = scan(&identity(root.to_str().unwrap()), 1 << 26)
        .err()
        .unwrap();
    assert_eq!(refusal.kind, RefusalKind::ParseWork);
    assert!(reply_of(Profile::TypeScript, &request)
        .unwrap_err()
        .contains("parse_work_limit"));
}

#[test]
fn measure_scan_input_from_public_corpus_roots() {
    let Some(manifest) = std::env::var_os("ARCHKEEL_SCAN_INPUT_ROOTS") else {
        return;
    };
    let cases: Vec<(String, String, String)> =
        serde_json::from_slice(&std::fs::read(manifest).unwrap()).unwrap();
    for (name, path, config_path) in cases {
        let root = crate::repository::Root::of(&path).unwrap();
        let Ok(config) = crate::config_resolve::resolve(
            &root,
            "",
            crate::config_resolve::TomlSource::Explicit(&config_path),
            None,
            true,
            Some(1 << 26),
        ) else {
            continue;
        };
        let identity = Identity {
            config: &config_path,
            ..identity(&path)
        };
        let prepared =
            LanguagePrepared::prepare(&identity, Some(1 << 26), None::<&fn() -> Duration>, false)
                .unwrap();
        let request = serde_json::to_vec(&prepared.request.request).unwrap();
        let profile = config.profile;
        let reply = reply_of(profile, &request).unwrap();
        let distinct = input_bytes(&path, &reply);
        println!(
            "SCAN_INPUT {}",
            json!({
                "case": name, "charged": distinct, "distinct": distinct,
                "files": reply.facts.files.len(), "inputs": reply.facts.inputs.len(),
                "bound": SCAN_BYTES_CAP,
            })
        );
    }
}

fn guarded_rust(root: &str, request: &[u8]) -> (archkeel_facts::envelope::Reply, u64) {
    let reply = reply_of(Profile::Rust, request).unwrap();
    let charged = input_bytes(root, &reply);
    (reply, charged)
}

#[test]
fn a_rust_project_just_below_both_bounds_keeps_every_fact() {
    use std::fs;
    let root = crate::rust_tests::repository();
    let prefix = "/*";
    let suffix = "*/\npub const VALUE: u8 = 1;\n";
    let count = archkeel_snapshot::MAX_FILE_BYTES as usize - prefix.len() - suffix.len() - 1;
    let source = format!("{prefix}{}{suffix}", "a".repeat(count));
    assert_eq!(source.len(), archkeel_snapshot::MAX_FILE_BYTES as usize - 1);
    fs::write(root.join("src/work.rs"), source).unwrap();
    let mut modules = "mod work;\n".to_owned();
    for number in 0..20 {
        modules += &format!("mod padding{number};\n");
        fs::write(
            root.join(format!("src/padding{number}.rs")),
            format!("/*{}*/\npub const VALUE: u8 = 1;\n", "a".repeat(1 << 20)),
        )
        .unwrap();
    }
    fs::write(root.join("src/lib.rs"), modules).unwrap();
    let scanned = scan(&identity(root.to_str().unwrap()), 1 << 26).unwrap();
    let request = serde_json::to_vec(&scanned.request).unwrap();
    drop(scanned);
    let (_, charged) = guarded_rust(root.to_str().unwrap(), &request);
    let total = SCAN_BYTES_CAP;
    let mut remaining = (total - charged - 1) as usize;
    for number in 0..20 {
        let path = root.join(format!("src/padding{number}.rs"));
        let mut text = fs::read_to_string(&path).unwrap();
        let extra = remaining.min(archkeel_snapshot::MAX_FILE_BYTES as usize - text.len());
        text.insert_str(2, &"a".repeat(extra));
        fs::write(path, text).unwrap();
        remaining -= extra;
    }
    assert_eq!(remaining, 0);
    let before = crate::rust_tests::public_reply(&request);
    let (after, charged) = guarded_rust(root.to_str().unwrap(), &request);
    assert_eq!(charged, total - 1);
    let after = archkeel_store::ingest_typed(after).unwrap();
    let mut after = after.reply().clone();
    assert_eq!(
        after
            .facts
            .capabilities
            .resolution_features
            .pop()
            .as_deref(),
        Some("rust-item-routes-v2")
    );
    assert_eq!(
        serde_json::to_vec(before.reply()).unwrap(),
        serde_json::to_vec(&after).unwrap()
    );
    let path = root.join("src/padding19.rs");
    use std::io::Write;
    fs::OpenOptions::new()
        .append(true)
        .open(path)
        .unwrap()
        .write_all(b"  ")
        .unwrap();
    let refused = run::collect(Profile::Rust, &request).err().unwrap();
    assert_eq!(refused.kind, RefusalKind::ParseWork);
    assert!(refused.reason.contains("scan input exceeds"));
}
