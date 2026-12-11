// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Shared `CARGO_TARGET_DIR` soundness controls: verifies single shared target reuse without
//! stale receipts across feature toggles, source edits, and interrupted/corrupt builds.

use std::path::Path;

use archkeel_facts::type_reach::CompilerReceipts;

use super::{facts_of, real_tools, scratch, work_dirs, REAL};

fn assert_single_shared_target(work: &Path, made: &CompilerReceipts) {
    assert!(work.join("target").is_dir(), "shared work/target missing");
    for run in &made.runs {
        assert!(!work.join(run.config.dir_name()).join("target").exists());
        assert!(!work
            .join("indirect-analysis")
            .join(run.config.dir_name())
            .join("target")
            .exists());
    }
}

fn first_file(dir: &Path) -> std::path::PathBuf {
    std::fs::read_dir(dir)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path()
}

fn assert_interrupted_receipts_repaired(work: &Path, produce: &impl Fn() -> CompilerReceipts) {
    let pass1_file = first_file(&work.join("default/raw"));
    std::fs::write(&pass1_file, "{\"k\":\"build\"}\n").unwrap();
    let pass2_file = first_file(&work.join("indirect-analysis/default/raw"));
    std::fs::remove_file(&pass2_file).unwrap();

    let recovered = produce();
    assert!(recovered.analysis.runs.iter().all(|r| r.complete));
    assert!(
        std::fs::read_to_string(&pass1_file)
            .unwrap()
            .contains("\"k\":\"end\""),
        "truncated Pass-1 receipt was not repaired"
    );
    assert!(
        facts_of(&recovered.analysis.runs[0].run, "feat_probe").contains("\"indirect_call\""),
        "missing Pass-2 receipt was not repaired"
    );
}

fn assert_warm_hit_skips_cargo(work: &Path, produce: &impl Fn() -> CompilerReceipts) {
    let warm = produce();
    assert!(warm.analysis.runs.iter().all(|r| r.complete));
    for run in &warm.runs {
        let dir = run.config.dir_name();
        assert_eq!(
            std::fs::read_to_string(work.join(&dir).join("cargo.log")).unwrap(),
            "",
            "Pass 1 invoked Cargo on warm hit for {dir}"
        );
        assert_eq!(
            std::fs::read_to_string(work.join("indirect-analysis").join(&dir).join("cargo.log"))
                .unwrap(),
            "",
            "Pass 2 invoked Cargo on warm hit for {dir}"
        );
    }
}

fn assert_manifest_feature_edit_invalidates(
    work: &Path,
    manifest: &Path,
    lib_rs: &Path,
    produce: &impl Fn() -> CompilerReceipts,
) {
    std::fs::write(
        lib_rs,
        "pub fn plain() -> u8 { 1 }\n\
         #[cfg(feature = \"extra\")]\n\
         pub fn gated(f: fn() -> u8) -> u8 { f() }\n",
    )
    .unwrap();
    let _baseline = produce();
    std::fs::write(
        manifest,
        "[package]\nname = \"feat_probe\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\
         [features]\ndefault = [\"extra\"]\nextra = []\n",
    )
    .unwrap();
    let feat_edited = produce();
    assert!(feat_edited.analysis.runs.iter().all(|r| r.complete));
    assert!(
        facts_of(&feat_edited.analysis.runs[0].run, "feat_probe").contains("\"indirect_call\""),
        "default config reused stale receipt after Cargo.toml default feature changed"
    );
    assert!(
        std::fs::read_to_string(work.join("default/cargo.log"))
            .unwrap()
            .contains("Checking feat_probe"),
        "Pass 1 did not re-check default config after Cargo.toml edit"
    );
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn shared_target_controls_feature_toggle_source_edit_and_interrupted_receipts() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let tools = real_tools();
    let cache = scratch("shared-target-cache");
    let dir = scratch("shared-target-ws");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"feat_probe\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\
         [features]\ndefault = []\nextra = []\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Cargo.lock"),
        "version = 4\n\n[[package]]\nname = \"feat_probe\"\nversion = \"0.0.0\"\n",
    )
    .unwrap();
    let lib_rs = dir.join("src/lib.rs");
    std::fs::write(
        &lib_rs,
        "pub fn plain() -> u8 { 1 }\n\
         #[cfg(feature = \"extra\")]\n\
         pub fn gated(f: fn() -> u8) -> u8 { f() }\n",
    )
    .unwrap();
    let dir = dir.canonicalize().unwrap();
    let manifest = dir.join("Cargo.toml");
    let produce = || {
        tools
            .produce(&dir, &manifest, &cache)
            .map_err(|e| e.describe())
            .unwrap()
    };

    // 1. Cold run: all 4 configs covered, ONE shared `work/target`, zero per-config targets.
    let first = produce();
    let cfg_names: Vec<String> = first.runs.iter().map(|r| r.config.cfg_name()).collect();
    assert_eq!(
        cfg_names,
        [
            "default",
            "no-default-features",
            "all-features",
            "feature:feat_probe/extra"
        ]
    );
    assert!(first.analysis.runs.iter().all(|r| r.complete));
    let work = work_dirs(&cache).remove(0);
    assert_single_shared_target(&work, &first);
    for arun in &first.analysis.runs {
        let expected = matches!(
            arun.run.config.cfg_name().as_str(),
            "all-features" | "feature:feat_probe/extra"
        );
        assert_eq!(
            facts_of(&arun.run, "feat_probe").contains("\"indirect_call\""),
            expected,
            "{}",
            arun.run.config.cfg_name()
        );
    }

    // 1b. Warm hit: both Pass 1 and Pass 2 reuse sealed receipts across all 4 configs without invoking Cargo.
    assert_warm_hit_skips_cargo(&work, &produce);

    // 2. Source & feature-branch edit: move indirect call into default branch -> fresh facts in ALL configs.
    std::fs::write(
        &lib_rs,
        "pub fn plain(f: fn() -> u8) -> u8 { f() }\n\
         #[cfg(feature = \"extra\")]\n\
         pub fn gated() -> u8 { 2 }\n",
    )
    .unwrap();
    let edited = produce();
    assert!(edited.analysis.runs.iter().all(|r| r.complete));
    for arun in &edited.analysis.runs {
        assert!(
            facts_of(&arun.run, "feat_probe").contains("\"indirect_call\""),
            "stale receipt reused for {}",
            arun.run.config.cfg_name()
        );
    }

    // 3. Interrupted build simulation: truncate Pass-1 and delete Pass-2 receipts -> cleanly repaired.
    assert_interrupted_receipts_repaired(&work, &produce);

    // 4. Manifest feature-definition edit (without touching Cargo.lock or sources) invalidates both caches.
    assert_manifest_feature_edit_invalidates(&work, &manifest, &lib_rs, &produce);
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn virtual_workspace_root_manifest_edit_invalidates_both_caches() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let tools = real_tools();
    let cache = scratch("virtual-ws-cache");
    let dir = scratch("virtual-ws-root");
    std::fs::create_dir_all(dir.join("member/src")).unwrap();
    let root_manifest = dir.join("Cargo.toml");
    std::fs::write(
        &root_manifest,
        "[workspace]\nmembers = [\"member\"]\nresolver = \"2\"\n\n\
         [workspace.package]\nedition = \"2021\"\ndescription = \"v1\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Cargo.lock"),
        "version = 4\n\n[[package]]\nname = \"virt_member\"\nversion = \"0.0.0\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("member/Cargo.toml"),
        "[package]\nname = \"virt_member\"\nversion = \"0.0.0\"\n\
         edition.workspace = true\ndescription.workspace = true\n",
    )
    .unwrap();
    std::fs::write(dir.join("member/src/lib.rs"), "pub fn f() {}\n").unwrap();
    let dir = dir.canonicalize().unwrap();
    let manifest = dir.join("Cargo.toml");
    let produce = || {
        tools
            .produce(&dir, &manifest, &cache)
            .map_err(|e| e.describe())
            .unwrap()
    };

    let first = produce();
    assert!(first.analysis.runs.iter().all(|r| r.complete));
    let work = work_dirs(&cache).remove(0);
    assert_warm_hit_skips_cargo(&work, &produce);

    // Edit only the virtual workspace root `Cargo.toml`; `Cargo.lock`, member manifests, and `.rs` files stay untouched.
    std::fs::write(
        &manifest,
        "[workspace]\nmembers = [\"member\"]\nresolver = \"2\"\n\n\
         [workspace.package]\nedition = \"2021\"\ndescription = \"v2\"\n",
    )
    .unwrap();
    let after = produce();
    assert!(after.analysis.runs.iter().all(|r| r.complete));
    assert!(
        std::fs::read_to_string(work.join("default/cargo.log"))
            .unwrap()
            .contains("Checking virt_member"),
        "Pass 1 reused stale receipts after virtual workspace root Cargo.toml edit"
    );
    assert!(
        std::fs::read_to_string(work.join("indirect-analysis/default/cargo.log"))
            .unwrap()
            .contains("Checking virt_member"),
        "Pass 2 reused stale receipts after virtual workspace root Cargo.toml edit"
    );
}
