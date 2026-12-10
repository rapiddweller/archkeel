// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{real_tools, scratch, work_dirs, FactsTools, REAL};
use archkeel_facts::envelope::{Dirty, Facts};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{RustRequest, RustSettings, Scope, Snapshot};
use archkeel_facts::type_reach::CompilerReceipts;
use std::path::PathBuf;

pub(super) fn source_facts(dir: &std::path::Path) -> Facts {
    let request = RustRequest {
        protocol_version: Version::V8,
        snapshot: Snapshot {
            root: dir.to_str().unwrap().to_owned(),
            git_head: "a".repeat(40),
            dirty: Dirty::Known(false),
        },
        scope: Scope {
            roots: vec![".".to_owned()],
            namespace: "probe".to_owned(),
            exclude_test_sources: Some(false),
        },
        resolver: RustSettings {},
    };
    archkeel_rust_collector::typed_reply(
        &request,
        archkeel_rust_collector::provenance(),
        Version::V8,
        None,
        None,
        &[],
    )
    .unwrap()
    .facts
}

fn assert_partial(
    receipts: &CompilerReceipts,
    facts: &Facts,
    root: &std::path::Path,
    verified: &[(
        archkeel_facts::type_reach::Config,
        std::collections::BTreeMap<String, String>,
    )],
) {
    let (calls, _) = crate::rustc_facts::read_indirect(Some(receipts), facts, root, verified);
    assert!(!calls.complete);
}

#[derive(Debug)]
enum FailureMode {
    CompileError,
    DriverCrash,
    Partial,
    NoReceipts,
    ConcurrentWriter,
}

#[cfg(unix)]
#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn failed_production_builds_do_not_publish_complete_receipts() {
    use std::os::unix::fs::PermissionsExt;

    let _one = REAL.lock().unwrap_or_else(|error| error.into_inner());
    let _tools = real_tools();
    for mode in [
        FailureMode::CompileError,
        FailureMode::DriverCrash,
        FailureMode::Partial,
        FailureMode::NoReceipts,
        FailureMode::ConcurrentWriter,
    ] {
        let cache = scratch("seal-failure-cache");
        let dir = scratch("seal-failure-workspace");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"seal_probe\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("Cargo.lock"),
            "version = 4\n\n[[package]]\nname = \"seal_probe\"\nversion = \"0.0.0\"\n",
        )
        .unwrap();
        let source = dir.join("src/lib.rs");
        let asset = dir.join("src/asset.bin");
        std::fs::write(&asset, [0xff]).unwrap();
        std::fs::write(
            &source,
            "pub static DATA: &[u8] = include_bytes!(\"asset.bin\");\npub fn value() -> u8 { 1 }\n",
        )
        .unwrap();
        let facts = source_facts(&dir);
        let crash = cache.join("crashing-driver");
        std::fs::write(&crash, "#!/bin/sh\nexit 77\n").unwrap();
        std::fs::set_permissions(&crash, std::fs::Permissions::from_mode(0o755)).unwrap();
        let rustup = PathBuf::from(std::env::var("HOME").unwrap()).join(".cargo/bin/rustup");
        let action = match mode {
            FailureMode::CompileError => format!("printf 'invalid rust !\\n' > \"{}\"", source.display()),
            FailureMode::DriverCrash => format!("export RUSTC_WORKSPACE_WRAPPER=\"{}\"", crash.display()),
            FailureMode::Partial => format!(
                "\"{}\" \"$@\"\n  status=$?\n  for file in \"$AK_FACTS_DIR\"/*.jsonl; do [ -f \"$file\" ] || continue; printf '{{' > \"$file\"; break; done\n  exit \"$status\"",
                rustup.display()
            ),
            FailureMode::NoReceipts => format!(
                "\"{}\" \"$@\"\n  status=$?\n  for file in \"$AK_FACTS_DIR\"/*.jsonl; do [ -f \"$file\" ] || continue; mv \"$file\" \"{}.receipt\"; done\n  exit \"$status\"",
                rustup.display(),
                cache.join("withheld").display()
            ),
            FailureMode::ConcurrentWriter => format!(
                "(printf x >> \"{}\") &\n  writer=$!\n  \"{}\" \"$@\"\n  status=$?\n  wait \"$writer\"\n  printf x >> \"{}\"\n  exit \"$status\"",
                asset.display(),
                rustup.display(),
                asset.display()
            ),
        };
        let wrapper = cache.join("production-failure");
        std::fs::write(
            &wrapper,
            format!(
                "#!/bin/sh\nif [ \"$4\" = check ] && [ \"$AK_FACTS_INDIRECT_CALLS\" = 1 ]; then\n  {action}\nfi\nexec \"{}\" \"$@\"\n",
                rustup.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
        let made = FactsTools { rustup: wrapper }
            .produce(&dir, &dir.join("Cargo.toml"), &cache)
            .map_err(|error| error.describe())
            .unwrap();
        assert!(
            made.analysis.runs.iter().all(|run| !run.complete),
            "{mode:?}"
        );
        assert_partial(&made, &facts, &dir, &[]);
        let work = work_dirs(&cache).remove(0).join("indirect-analysis");
        for config in std::fs::read_dir(work).unwrap() {
            assert!(
                !config.unwrap().path().join("raw.index").exists(),
                "{mode:?}"
            );
        }
    }
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn warm_receipts_changed_during_cargo_are_not_complete() {
    use std::os::unix::fs::PermissionsExt;

    let _one = REAL.lock().unwrap_or_else(|error| error.into_inner());
    let tools = real_tools();
    let cache = scratch("warm-seal-failure-cache");
    let dir = scratch("warm-seal-failure-workspace");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"warm_seal_probe\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Cargo.lock"),
        "version = 4\n\n[[package]]\nname = \"warm_seal_probe\"\nversion = \"0.0.0\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/lib.rs"),
        "pub static DATA: &[u8] = include_bytes!(\"asset.bin\");\n",
    )
    .unwrap();
    let asset = dir.join("src/asset.bin");
    std::fs::write(&asset, [0xff]).unwrap();
    let manifest = dir.join("Cargo.toml");
    let facts = source_facts(&dir);
    let mut first = tools
        .produce(&dir, &manifest, &cache)
        .map_err(|error| error.describe())
        .unwrap();
    assert!(first.analysis.runs.iter().all(|run| run.complete));
    let checked = crate::rustc_facts_preparation::recheck_published(&mut first, &dir);
    let verified = crate::rustc_facts_preparation::accept_published(&mut first, checked);
    assert!(
        crate::rustc_facts::read_indirect(Some(&first), &facts, &dir, &verified)
            .0
            .complete
    );
    std::fs::write(&asset, [0xfe]).unwrap();
    assert_partial(&first, &facts, &dir, &verified);
    crate::rustc_facts_preparation::recheck_published(&mut first, &dir);
    assert!(first.analysis.runs.iter().all(|run| !run.complete));
    std::fs::write(&asset, [0xff]).unwrap();
    let mut mixed = tools
        .produce(&dir, &manifest, &cache)
        .map_err(|error| error.describe())
        .unwrap();
    let checked = crate::rustc_facts_preparation::recheck_published(&mut mixed, &dir);
    let failed = &mixed.analysis.runs[0].run;
    let receipt = failed.dir.join(format!("{}.jsonl", failed.units[0]));
    let text = std::fs::read_to_string(&receipt).unwrap();
    std::fs::write(receipt, text.replacen('\n', " \n", 1)).unwrap();
    let verified = crate::rustc_facts_preparation::accept_published(&mut mixed, checked);
    assert!(!mixed.analysis.runs[0].complete);
    assert!(mixed.analysis.runs[1..].iter().all(|run| run.complete));
    assert_partial(&mixed, &facts, &dir, &verified);
    let rustup = PathBuf::from(std::env::var("HOME").unwrap()).join(".cargo/bin/rustup");
    let wrapper = cache.join("change-after-warm-build");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nif [ \"$4\" = check ] && [ \"$AK_FACTS_INDIRECT_CALLS\" = 1 ]; then\n  \"{}\" \"$@\"\n  status=$?\n  printf x >> \"{}\"\n  exit \"$status\"\nfi\nexec \"{}\" \"$@\"\n",
            rustup.display(),
            asset.display(),
            rustup.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    // Change the input asset so the warm cache misses and triggers a warm Cargo rebuild during which `wrapper` mutates it.
    std::fs::write(&asset, [0xfe]).unwrap();
    let made = FactsTools { rustup: wrapper }
        .produce(&dir, &manifest, &cache)
        .map_err(|error| error.describe())
        .unwrap();
    assert!(made.analysis.runs.iter().all(|run| !run.complete));
    assert_partial(&made, &facts, &dir, &[]);
    for config in std::fs::read_dir(work_dirs(&cache).remove(0).join("indirect-analysis")).unwrap()
    {
        assert!(!config.unwrap().path().join("raw.index").exists());
    }
}

#[cfg(unix)]
#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn a_binary_changed_during_a_cold_build_cannot_give_complete_receipts() {
    use std::os::unix::fs::PermissionsExt;

    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let cache = scratch("changing-binary-cache");
    let dir = scratch("changing-binary-workspace");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"changing_binary\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Cargo.lock"),
        "version = 4\n\n[[package]]\nname = \"changing_binary\"\nversion = \"0.0.0\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/lib.rs"),
        "pub static DATA: &[u8] = include_bytes!(\"asset.bin\");\n",
    )
    .unwrap();
    let asset = dir.join("src/asset.bin");
    std::fs::write(&asset, [0xff]).unwrap();
    let rustup = PathBuf::from(std::env::var("HOME").unwrap()).join(".cargo/bin/rustup");
    let wrapper = cache.join("change-after-build");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nif [ \"$4\" = check ] && [ \"$AK_FACTS_INDIRECT_CALLS\" = 1 ]; then\n  \"{}\" \"$@\"\n  status=$?\n  printf x >> \"{}\"\n  exit \"$status\"\nfi\nexec \"{}\" \"$@\"\n",
            rustup.display(),
            asset.display(),
            rustup.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    // Change the input asset so the warm cache misses and triggers a warm Cargo rebuild during which `wrapper` mutates it.
    std::fs::write(&asset, [0xfe]).unwrap();
    let made = FactsTools { rustup: wrapper }
        .produce(&dir, &dir.join("Cargo.toml"), &cache)
        .map_err(|error| error.describe())
        .unwrap();
    assert!(made.analysis.runs.iter().all(|run| !run.complete));
    for config in std::fs::read_dir(work_dirs(&cache).remove(0).join("indirect-analysis")).unwrap()
    {
        assert!(!config.unwrap().path().join("raw.index").exists());
    }
}
