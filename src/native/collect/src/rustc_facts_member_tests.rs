// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: `rustc_facts_indirect.rs`. Two workspace members `a` and `b` run through the real compiler:
// the written coverage binds to each unit, and in this two-member fixture the sites of `cargo check` equal
// the sites of `cargo build` (the measured case of AD-3415; no wider claim). Run: `make rustc-facts-e2e`.

use super::seal_tests::source_facts;
use super::{real_tools, FactsTools, REAL};
use crate::rustc_facts::tests::{scratch, work_dirs};
use archkeel_facts::indirect_calls::IndirectCalls;
use archkeel_facts::type_reach::CompilerReceipts;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const B: &str = "\
#[inline]
pub fn call_dyn(f: &dyn Fn(u32) -> u32, x: u32) -> u32 {
    f(x)
}
#[inline]
pub fn call_ptr(f: fn(u32) -> u32, x: u32) -> u32 {
    f(x)
}
pub fn generic_used<F: Fn(u32) -> u32>(f: F, x: u32) -> u32 {
    f(x)
}
pub fn unused_generic<T>(x: T, f: fn(T)) {
    f(x)
}
pub fn unused_dyn_generic<T: Iterator<Item = u32>>(t: T) -> u32 {
    let mut t = t;
    let d: &mut dyn Iterator<Item = u32> = &mut t;
    d.next().unwrap_or(0)
}
";

const A: &str = "\
pub fn through_inline(x: u32) -> u32 {
    b::call_dyn(&|v| v + 1, x)
}
fn inc(v: u32) -> u32 {
    v + 1
}
pub fn through_ptr(x: u32) -> u32 {
    b::call_ptr(inc, x)
}
pub fn erased(cb: &dyn Fn(u32) -> u32) -> u32 {
    b::call_dyn(cb, 1)
}
pub fn generic_call(x: u32) -> u32 {
    b::generic_used(|v| v + 2, x)
}
";

fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A workspace of two members: `a` uses `b`.
fn workspace(dir: &Path) {
    write(
        dir,
        "Cargo.toml",
        "[workspace]\nmembers = [\"a\", \"b\"]\nresolver = \"2\"\n",
    );
    write(
        dir,
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"0.0.0\"\ndependencies = [\n \"b\",\n]\n\n\
         [[package]]\nname = \"b\"\nversion = \"0.0.0\"\n",
    );
    write(
        dir,
        "a/Cargo.toml",
        "[package]\nname = \"a\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[dependencies]\nb = { path = \"../b\" }\n",
    );
    write(dir, "a/src/lib.rs", A);
    write(
        dir,
        "b/Cargo.toml",
        "[package]\nname = \"b\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    );
    write(dir, "b/src/lib.rs", B);
}

type Site = (String, u64, String, String, Vec<String>);

fn sites(calls: &IndirectCalls) -> BTreeSet<Site> {
    calls
        .sites
        .iter()
        .map(|call| {
            let mut kinds: Vec<_> = call.kinds.iter().map(|kind| format!("{kind:?}")).collect();
            kinds.sort();
            (
                call.site.file.clone(),
                call.site.line,
                call.site.caller.clone(),
                call.site.owner_file.clone(),
                kinds,
            )
        })
        .collect()
}

fn read(made: &mut CompilerReceipts, dir: &Path) -> IndirectCalls {
    let facts = source_facts(dir);
    let checked = crate::rustc_facts_preparation::recheck_published(made, dir);
    let verified = crate::rustc_facts_preparation::accept_published(made, checked);
    crate::rustc_facts::read_indirect(Some(made), &facts, dir, &verified).0
}

/// A `rustup` that runs the analysis pass as `cargo build --release`: the build path of AD-2260.
fn build_tools(dir: &Path) -> FactsTools {
    use std::os::unix::fs::PermissionsExt;
    let rustup = PathBuf::from(std::env::var("HOME").unwrap()).join(".cargo/bin/rustup");
    let wrapper = dir.join("analysis-as-build");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nif [ \"$4\" = check ] && [ \"$AK_FACTS_INDIRECT_CALLS\" = 1 ]; then\n  \
             channel=$2\n  shift 4\n  exec \"{}\" run \"$channel\" cargo build \"$@\"\nfi\nexec \"{}\" \"$@\"\n",
            rustup.display(),
            rustup.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    FactsTools { rustup: wrapper }
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn check_and_build_give_the_same_sites_across_a_member_boundary() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let tools = real_tools();
    let (root, cache_check, cache_build) = (
        scratch("members-workspace"),
        scratch("members-cache-check"),
        scratch("members-cache-build"),
    );
    let dir = root.canonicalize().unwrap();
    workspace(&dir);
    let manifest = dir.join("Cargo.toml");
    let mut checked = tools
        .produce(&dir, &manifest, &cache_check.canonicalize().unwrap())
        .map_err(|e| e.describe())
        .unwrap();
    let built_tools = build_tools(&cache_build.canonicalize().unwrap());
    let mut built = built_tools
        .produce(&dir, &manifest, &cache_build.canonicalize().unwrap())
        .map_err(|e| e.describe())
        .unwrap();
    let (with_check, with_build) = (read(&mut checked, &dir), read(&mut built, &dir));
    for (label, receipts) in [("check", &checked), ("build", &built)] {
        let runs: Vec<_> = receipts
            .analysis
            .runs
            .iter()
            .map(|run| {
                (
                    run.run.config.cfg_name(),
                    run.complete,
                    run.run.units.clone(),
                )
            })
            .collect();
        eprintln!("MEMBERS {label} runs: {runs:?}");
    }
    for (label, calls) in [("check", &with_check), ("build", &with_build)] {
        eprintln!(
            "MEMBERS {label}: complete={} sites={:?}",
            calls.complete,
            sites(calls)
        );
        for call in &calls.sites {
            eprintln!(
                "MEMBERS {label} row {}:{} owner={} runtime_site={} witness={} operations={:?}",
                call.site.file,
                call.site.line,
                call.site.owner_file,
                call.runtime_site.is_some(),
                call.witness.is_some(),
                call.operations
            );
        }
    }
    // The sites, owners and kinds are equal. The completeness differs in one direction: under `build`, MIR
    // inlining copies the body of `b::call_dyn` into `a`, a site of `b` is then seen from two bodies with
    // two source texts and has no single witness (`runtime_site` is none, so `complete` is false). Under
    // `check` the body of `b` is not inlined into `a`: each site has one witness.
    assert!(with_check.complete);
    assert_eq!(sites(&with_check), sites(&with_build));
    // A site exists for each dynamic form: the inlined `dyn` call and the pointer call of `b`, the erased
    // handover in `a`, and the unused generic code of `b`.
    let lines: BTreeSet<_> = sites(&with_check)
        .into_iter()
        .map(|site| (site.0, site.1))
        .collect();
    assert!(lines.iter().any(|(file, _)| file == "b/src/lib.rs"));
    assert!(lines.iter().any(|(file, _)| file == "a/src/lib.rs"));
}

/// Replace a unit receipt by one that says it did not write the written inventory, and give the index the new
/// hash, as a damaged or mixed set would look after a partial run.
fn make_unit_unwritten(raw: &Path, unit_prefix: &str) {
    let file = std::fs::read_dir(raw)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(unit_prefix)
        })
        .unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    let mut lines: Vec<String> = text
        .lines()
        .filter(|line| {
            !["door_bindings", "door_site", "door_unlocated"]
                .iter()
                .any(|kind| line.starts_with(&format!("{{\"k\":\"{kind}\"")))
        })
        .map(|line| line.replace("\"written\":true", "\"written\":false"))
        .collect();
    lines.pop();
    let end = format!("{{\"k\":\"end\",\"lines\":{}}}", lines.len());
    lines.push(end);
    let changed = format!("{}\n", lines.join("\n"));
    std::fs::write(&file, changed.as_bytes()).unwrap();
    let index = raw.with_extension("index");
    let mut contents: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    contents["receipts"][file.file_name().unwrap().to_str().unwrap()] =
        serde_json::json!(archkeel_facts::identity::sha256_hex(changed.as_bytes()));
    std::fs::write(&index, serde_json::to_vec(&contents).unwrap()).unwrap();
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn a_partial_written_set_is_not_reused_and_its_coverage_is_not_complete() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let tools = real_tools();
    let (root, store) = (scratch("partial-workspace"), scratch("partial-cache"));
    let (dir, cache) = (root.canonicalize().unwrap(), store.canonicalize().unwrap());
    workspace(&dir);
    let manifest = dir.join("Cargo.toml");
    let first = tools
        .produce(&dir, &manifest, &cache)
        .map_err(|e| e.describe())
        .unwrap();
    assert!(first.analysis.runs.iter().all(|run| run.complete));
    let base = work_dirs(&cache)
        .remove(0)
        .join("indirect-analysis/default");
    // Member `a` keeps its written rows, member `b` has none.
    make_unit_unwritten(&base.join("raw"), "b-");
    let mixed = tools
        .produce(&dir, &manifest, &cache)
        .map_err(|e| e.describe())
        .unwrap();
    let log = std::fs::read_to_string(base.join("cargo.log")).unwrap();
    assert!(
        log.contains("Checking b "),
        "the partial set was reused instead of made again: {log}"
    );
    assert!(mixed.analysis.runs.iter().all(|run| run.complete));
    // The new set is uniform: each unit states that it wrote the written inventory.
    for entry in std::fs::read_dir(base.join("raw")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|x| x == "jsonl") {
            let text = std::fs::read_to_string(path).unwrap();
            assert!(
                text.contains("\"k\":\"indirect_inventory\",\"complete\":true,\"written\":true")
            );
        }
    }
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn a_unit_without_a_receipt_is_not_covered_even_when_the_index_agrees() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let tools = real_tools();
    let (root, store) = (scratch("coverage-workspace"), scratch("coverage-cache"));
    let (dir, cache) = (root.canonicalize().unwrap(), store.canonicalize().unwrap());
    workspace(&dir);
    let manifest = dir.join("Cargo.toml");
    let first = tools
        .produce(&dir, &manifest, &cache)
        .map_err(|e| e.describe())
        .unwrap();
    assert!(first.analysis.runs.iter().all(|run| run.complete));
    let base = work_dirs(&cache)
        .remove(0)
        .join("indirect-analysis/default");
    // Remove the receipt of member `b` and its entry in the index: the files and the index agree, so the
    // sealed set is valid. Only the units that Cargo reports can show that `b` has no receipt.
    let raw = base.join("raw");
    let gone = std::fs::read_dir(&raw)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.file_name().unwrap().to_string_lossy().starts_with("b-"))
        .unwrap();
    let name = gone.file_name().unwrap().to_string_lossy().into_owned();
    std::fs::remove_file(&gone).unwrap();
    let index = raw.with_extension("index");
    let mut held: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    held["receipts"]
        .as_object_mut()
        .unwrap()
        .remove(&name)
        .unwrap();
    std::fs::write(&index, serde_json::to_vec(&held).unwrap()).unwrap();
    let again = tools
        .produce(&dir, &manifest, &cache)
        .map_err(|e| e.describe())
        .unwrap();
    let log = std::fs::read_to_string(base.join("cargo.log")).unwrap();
    assert!(
        log.contains("Checking b "),
        "the missing unit was not analyzed again: {log}"
    );
    for run in &again.analysis.runs {
        assert!(run.complete);
        assert!(
            run.run.units.iter().any(|unit| unit.starts_with("b-")),
            "{:?}",
            run.run.units
        );
    }
}
