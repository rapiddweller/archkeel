// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: `rustc_facts.rs`. These tests run the real toolchain, so they are ignored: `make
// rustc-facts-e2e` runs them.

use crate::rustc_facts::tests::{scratch, work_dirs};
use crate::rustc_facts::{channel, toolchain, FactsTools};
use archkeel_facts::type_reach::{CompilerReceipts, CompilerRun, Unavailable};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "rustc_facts_seal_tests.rs"]
#[cfg(unix)]
mod seal_tests;

/// The real runs use one test at a time to limit disk and CPU use.
static REAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The system tools. A test that needs `rustc-dev` fails with the cause when it is missing: it runs
/// only on request (`make rustc-facts-e2e`), so a missing toolchain must not look like a pass.
fn real_tools() -> FactsTools {
    let tools = FactsTools::system();
    let ready = toolchain(&tools, channel().unwrap());
    let cause = ready.as_ref().err().map(Unavailable::describe);
    assert!(
        ready.is_ok(),
        "this test needs the pinned toolchain with rustc-dev: {cause:?}"
    );
    tools
}
/// The receipt directory shared by the two compiler end-to-end test invocations.
fn out_dir() -> PathBuf {
    let dir = PathBuf::from(std::env::var("ARCHKEEL_E2E_OUT").expect("set ARCHKEEL_E2E_OUT"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(name: &str, mut receipts: CompilerReceipts) {
    let runs = receipts.runs.iter_mut().map(|run| ("check", run)).chain(
        receipts
            .release
            .runs
            .iter_mut()
            .map(|release| ("linked", &mut release.run)),
    );
    let out = out_dir();
    for (index, (label, run)) in runs.enumerate() {
        if !run.dir.is_dir() {
            continue;
        }
        let target = out.join(format!("{name}-{label}-{index}"));
        std::fs::create_dir_all(&target).unwrap();
        for entry in std::fs::read_dir(&run.dir).unwrap() {
            let entry = entry.unwrap();
            std::fs::copy(entry.path(), target.join(entry.file_name())).unwrap();
        }
        run.dir = target;
    }
    std::fs::write(out.join(name), serde_json::to_vec(&receipts).unwrap()).unwrap();
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn the_producer_gives_facts_for_the_native_workspace() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let cache = scratch("real-cache");
    let tools = real_tools();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let made = tools
        .produce(&root, &root.join("native/Cargo.toml"), &cache)
        .map_err(|e| e.describe())
        .unwrap();
    // The three fixed configurations, and each feature of a member alone (the native workspace has six).
    let names: Vec<String> = made.runs.iter().map(|run| run.config.cfg_name()).collect();
    assert_eq!(
        names[..3],
        ["default", "no-default-features", "all-features"]
    );
    assert_eq!(names.len(), 9, "{names:?}");
    assert!(names[3..].iter().all(|n| n.starts_with("feature:")));
    write("native.json", made);
}

/// The driver names the cause of a generic, `Self` or `impl Trait` signature type (AD-3417).
#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn the_driver_names_generic_self_and_impl_trait_signature_types() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let cache = scratch("real-cache");
    let tools = real_tools();
    let dir = scratch("signature-causes").canonicalize().unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"t\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Cargo.lock"),
        "version = 4\n\n[[package]]\nname = \"t\"\nversion = \"0.0.0\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/lib.rs"),
        "pub struct Model;\n\
         impl Model {\n\
         pub fn many(items: impl IntoIterator<Item = Self>, id: &Self) -> Self { loop {} }\n\
         pub fn generic<T>(value: T) -> T { value }\n\
         }\n\
         pub trait Shape { fn me(&self) -> Self where Self: Sized; }\n\
         pub fn projected<I: Iterator>(items: I) -> I::Item { loop {} }\n\
         pub struct U;\n\
         pub fn concrete(value: U) -> U { value }\n\
         pub fn qualified(value: std::collections::BTreeMap<String, U>) -> U { loop {} }\n",
    )
    .unwrap();
    let made = tools
        .produce(&dir, &dir.join("Cargo.toml"), &cache)
        .map_err(|e| e.describe())
        .unwrap();
    let run = &made.runs[0];
    let mut shapes = std::collections::BTreeMap::new();
    for unit in &run.units {
        let text = std::fs::read_to_string(run.dir.join(format!("{unit}.jsonl"))).unwrap();
        for line in text.lines() {
            let record: Value = serde_json::from_str(line).unwrap();
            if record["k"] == "signature_type" {
                shapes.insert(
                    record["type"]["text"].as_str().unwrap().to_owned(),
                    record["type"].clone(),
                );
            }
        }
    }
    let binding = |shape: &Value| shape["binding"]["binding"].as_str().map(str::to_owned);
    let cause = |shape: &Value| shape["binding"]["cause"].as_str().map(str::to_owned);
    // `Self` in an impl links the struct; `impl Trait` keeps its child.
    assert_eq!(
        binding(&shapes["Self"]),
        Some("source".to_owned()),
        "{shapes:#?}"
    );
    assert_eq!(binding(&shapes["&Self"]), Some("source".to_owned()));
    let opaque = &shapes["impl IntoIterator<Item = Self>"];
    assert_eq!(
        binding(&opaque["args"][0]),
        Some("source".to_owned()),
        "{opaque}"
    );
    // A type parameter, a projection: their own causes, never `hidden`.
    assert_eq!(cause(&shapes["T"]), Some("generic_parameter".to_owned()));
    assert_eq!(
        cause(&shapes["I::Item"]),
        Some("associated_type".to_owned())
    );
    assert!(shapes
        .values()
        .all(|shape| cause(shape).as_deref() != Some("hidden")));
    // Negative control: nearby forms that are NOT a generic, a trait `Self` or a projection. A
    // concrete struct named like a type parameter, and a qualified path, keep their real binding.
    let false_causes = ["generic_parameter", "trait_self", "associated_type"];
    for text in ["U", "std::collections::BTreeMap<String, U>"] {
        let found = &shapes[text];
        let heads = [found, &found["head"]];
        assert!(
            heads
                .iter()
                .all(|shape| !cause(shape).is_some_and(|c| false_causes.contains(&c.as_str()))),
            "{text}: {found}"
        );
    }
    assert_eq!(
        binding(&shapes["U"]),
        Some("source".to_owned()),
        "{:?}",
        shapes["U"]
    );
    assert_eq!(
        binding(&shapes["std::collections::BTreeMap<String, U>"]["head"]),
        Some("imported".to_owned())
    );
    assert_eq!(
        binding(&shapes["std::collections::BTreeMap<String, U>"]["args"][1]),
        Some("source".to_owned())
    );
}

/// A workspace whose `.cargo/config.toml` adds `--cfg foo` for the build and for the host target.
#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn a_cargo_config_file_cannot_change_the_cfg_of_the_facts() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let cache = scratch("real-cache");
    let tools = real_tools();
    let scratch = scratch("cfg-leak");
    let dir = scratch.canonicalize().unwrap();
    let host = toolchain(&tools, channel().unwrap()).ok().unwrap();
    let host = host
        .lines()
        .find_map(|l| l.strip_prefix("host: "))
        .unwrap()
        .to_string();
    std::fs::create_dir_all(dir.join(".cargo")).unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let config = format!("[build]\nrustflags = [\"--cfg\", \"foo\"]\n[target.{host}]\nrustflags = [\"--cfg\", \"bar\"]\n");
    std::fs::write(dir.join(".cargo/config.toml"), config).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"t\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Cargo.lock"),
        "version = 4\n\n[[package]]\nname = \"t\"\nversion = \"0.0.0\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("src/lib.rs"), "pub fn f() {}\n").unwrap();
    let made = tools
        .produce(&dir, &dir.join("Cargo.toml"), &cache)
        .map_err(|e| e.describe())
        .unwrap();
    let work = work_dirs(&cache).remove(0);
    for run in &made.runs {
        assert!(!run.units.is_empty());
        let log =
            std::fs::read_to_string(work.join(run.config.dir_name()).join("cargo.log")).unwrap();
        assert!(log.contains("archkeel-rustc-facts: completed unit t"));
        for unit in &run.units {
            let text = std::fs::read_to_string(run.dir.join(format!("{unit}.jsonl"))).unwrap();
            assert!(text.lines().next().unwrap().contains("\"cfg_args\":[]"));
        }
    }
    let log = std::fs::read_to_string(work.join("indirect-release/default/cargo.log")).unwrap();
    assert!(log.contains("archkeel-rustc-facts: completed unit t"));
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn production_receipts_are_reused_only_when_their_inputs_match() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let cache = scratch("release-cache");
    let tools = real_tools();
    let dir = scratch("release-workspace");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"release_cache_probe\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Cargo.lock"),
        "version = 4\n\n[[package]]\nname = \"release_cache_probe\"\nversion = \"0.0.0\"\n",
    )
    .unwrap();
    let source = dir.join("src/lib.rs");
    let asset = dir.join("src/asset.bin");
    std::fs::write(&asset, [0xff, 0x01]).unwrap();
    std::fs::write(
        &source,
        "pub static DATA: &[u8] = include_bytes!(\"asset.bin\");\npub fn value() -> u8 { 1 }\n",
    )
    .unwrap();
    let dir = dir.canonicalize().unwrap();
    let manifest = dir.join("Cargo.toml");
    let run = || {
        tools
            .produce(&dir, &manifest, &cache)
            .map_err(|error| error.describe())
            .unwrap()
    };
    let first = run();
    assert!(first.release.runs.iter().all(|run| run.complete));
    let base = work_dirs(&cache).remove(0).join("indirect-release/default");
    assert!(
        base.join("raw.index").is_file(),
        "the cold receipt was not sealed"
    );
    let first_text = facts_of(&first.release.runs[0].run, "release_cache_probe");
    assert!(first_text.contains(&archkeel_facts::identity::sha256_hex(&[0xff, 0x01])));
    let warm = run();
    assert!(warm.release.runs.iter().all(|run| run.complete));
    assert_eq!(
        first_text,
        facts_of(&warm.release.runs[0].run, "release_cache_probe")
    );
    let log = std::fs::read_to_string(base.join("cargo.log")).unwrap();
    assert!(!log.contains("Compiling release_cache_probe"));
    std::fs::write(&asset, [0xff, 0x02]).unwrap();
    let edited_asset = run();
    assert!(edited_asset.release.runs.iter().all(|run| run.complete));
    assert!(
        facts_of(&edited_asset.release.runs[0].run, "release_cache_probe")
            .contains(&archkeel_facts::identity::sha256_hex(&[0xff, 0x02]))
    );
    std::fs::write(
        &source,
        "pub static DATA: &[u8] = include_bytes!(\"asset.bin\");\npub fn value(f: fn() -> u8) -> u8 { f() }\n",
    )
    .unwrap();
    let edited = run();
    assert!(edited.release.runs.iter().all(|run| run.complete));
    assert_ne!(
        first_text,
        facts_of(&edited.release.runs[0].run, "release_cache_probe")
    );
    assert!(
        facts_of(&edited.release.runs[0].run, "release_cache_probe").contains("\"indirect_call\"")
    );
    let raw = base.join("raw");
    let file = std::fs::read_dir(&raw)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    std::fs::write(&file, "corrupt").unwrap();
    let repaired = run();
    assert!(repaired.release.runs.iter().all(|run| run.complete));
    assert_ne!(std::fs::read_to_string(&file).unwrap(), "corrupt");
    changed_bindings_rebuild(&run, &base, &raw, &file);
    std::fs::remove_file(&file).unwrap();
    assert!(run().release.runs.iter().all(|run| run.complete));
    #[cfg(unix)]
    failed_rebuild_does_not_publish_old_receipts(&raw, &cache, &dir, &manifest);
}

#[cfg(unix)]
fn failed_rebuild_does_not_publish_old_receipts(
    raw: &Path,
    cache: &Path,
    dir: &Path,
    manifest: &Path,
) {
    use std::os::unix::fs::PermissionsExt;
    let receipt = std::fs::read_dir(raw)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    std::fs::write(receipt, "stale").unwrap();
    let wrapper = cache.join("refuse-clean");
    let rustup = PathBuf::from(std::env::var("HOME").unwrap()).join(".cargo/bin/rustup");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nif [ \"$4\" = clean ]; then exit 1; fi\nexec \"{}\" \"$@\"\n",
            rustup.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let blocked = FactsTools { rustup: wrapper }
        .produce(dir, manifest, cache)
        .map_err(|error| error.describe())
        .unwrap();
    assert!(!blocked.release.runs[0].complete);
    assert!(blocked.release.runs[0].run.units.is_empty());
    assert!(!raw.with_extension("index").exists());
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
            "#!/bin/sh\nif [ \"$4\" = build ] && [ -n \"$AK_FACTS_DIR\" ]; then\n  \"{}\" \"$@\"\n  status=$?\n  printf x >> \"{}\"\n  exit \"$status\"\nfi\nexec \"{}\" \"$@\"\n",
            rustup.display(),
            asset.display(),
            rustup.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let made = FactsTools { rustup: wrapper }
        .produce(&dir, &dir.join("Cargo.toml"), &cache)
        .map_err(|error| error.describe())
        .unwrap();
    assert!(made.release.runs.iter().all(|run| !run.complete));
    for config in std::fs::read_dir(work_dirs(&cache).remove(0).join("indirect-release")).unwrap() {
        assert!(!config.unwrap().path().join("raw.index").exists());
    }
}

fn changed_bindings_rebuild(
    run: &impl Fn() -> CompilerReceipts,
    base: &Path,
    raw: &Path,
    file: &Path,
) {
    for (field, wrong) in [
        ("driver_sha256", serde_json::json!("wrong")),
        ("rustc", serde_json::json!("wrong")),
        ("target_triple", serde_json::json!("wrong")),
        ("cfg", serde_json::json!("wrong")),
        ("cargo_lock_sha256", serde_json::json!("wrong")),
        ("unit", serde_json::json!("wrong")),
        ("exclude_test_registrations", serde_json::json!(true)),
    ] {
        let text = std::fs::read_to_string(file).unwrap();
        let (header, rows) = text.split_once('\n').unwrap();
        let mut header: Value = serde_json::from_str(header).unwrap();
        header[field] = wrong;
        let changed = format!("{}\n{rows}", serde_json::to_string(&header).unwrap());
        std::fs::write(file, changed.as_bytes()).unwrap();
        let index = raw.with_extension("index");
        let mut contents: Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
        contents["receipts"][file.file_name().unwrap().to_str().unwrap()] =
            serde_json::json!(archkeel_facts::identity::sha256_hex(changed.as_bytes()));
        std::fs::write(&index, serde_json::to_vec(&contents).unwrap()).unwrap();
        let repaired = run();
        assert!(
            repaired.release.runs.iter().all(|run| run.complete),
            "{field}"
        );
        let log = std::fs::read_to_string(base.join("cargo.log")).unwrap();
        assert!(log.contains("Compiling release_cache_probe"), "{field}");
    }
    for (field, wrong) in [
        ("profile", serde_json::json!("Debug")),
        ("keep_written", serde_json::json!(false)),
    ] {
        let index = raw.with_extension("index");
        let mut contents: Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
        contents[field] = wrong;
        std::fs::write(&index, serde_json::to_vec(&contents).unwrap()).unwrap();
        assert!(run().release.runs.iter().all(|run| run.complete), "{field}");
        let log = std::fs::read_to_string(base.join("cargo.log")).unwrap();
        assert!(log.contains("Compiling release_cache_probe"), "{field}");
    }
}

/// A `[env]` table of the repository that forces the variables of the driver. The producer sets them with
/// `--config`, which ranks above every config file, so the run is the same as without the table.
#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn a_cargo_config_env_table_cannot_override_the_variables_of_the_driver() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let cache = scratch("real-cache");
    let tools = real_tools();
    let scratch = scratch("env-force");
    let dir = scratch.canonicalize().unwrap();
    std::fs::create_dir_all(dir.join(".cargo")).unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let forced = ["AK_FACTS_MEMBERS", "AK_FACTS_DIR", "AK_FACTS_REGISTRY"]
        .map(|name| format!("{name} = {{ value = \"/nonexistent\", force = true }}\n"));
    std::fs::write(
        dir.join(".cargo/config.toml"),
        format!("[env]\n{}", forced.concat()),
    )
    .unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"t\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Cargo.lock"),
        "version = 4\n\n[[package]]\nname = \"t\"\nversion = \"0.0.0\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("src/lib.rs"), "pub fn f() {}\n").unwrap();
    let made = tools
        .produce(&dir, &dir.join("Cargo.toml"), &cache)
        .map_err(|e| e.describe())
        .unwrap();
    assert!(made.runs.iter().all(|run| !run.units.is_empty()));
}

/// The text of each facts file of one configuration whose name starts with `krate-`.
fn facts_of(run: &CompilerRun, krate: &str) -> String {
    let prefix = format!("{krate}-");
    let files = std::fs::read_dir(&run.dir)
        .unwrap()
        .map(|e| e.unwrap().path());
    let mine = files.filter(|f| {
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        name.starts_with(&prefix) && !name.ends_with("-test.jsonl")
    });
    mine.map(|f| std::fs::read_to_string(f).unwrap()).collect()
}

fn has_renamed_door(text: &str) -> bool {
    let mut records = text
        .lines()
        .skip(1)
        .map(|row| serde_json::from_str::<Value>(row).unwrap());
    let table = records.next().unwrap();
    let name = |index: &Value| {
        let index = usize::try_from(index.as_u64()?).ok()?;
        table["v"].get(index)?.as_str()
    };
    records.any(|record| {
        let site = &record["site"];
        record["k"] == "door_site"
            && name(&record["file"]) == Some("crates/fx/src/mrenamed_c.rs")
            && site[0] == 0
            && name(&site[1]) == Some("rn_pkg")
            && name(&site[3]) == Some("erase_any")
    })
}

/// A scan with a warm cache after an edit of a dependent crate gives the facts of a cold scan. Cargo keeps
/// the unchanged members fresh, so the driver does not run for them: the crate ids of the members must
/// survive in the registry, or the written call to `rn_pkg::erase_any` loses its workspace owner.
#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn a_warm_scan_after_an_edit_gives_the_facts_of_a_cold_scan() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let cache = scratch("real-cache");
    let tools = real_tools();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/rust_reach_fixtures/coll");
    let ws = cache.join("warm-coll");
    std::fs::create_dir_all(&cache).unwrap();
    let _ = std::fs::remove_dir_all(&ws);
    let copied = Command::new("cp")
        .arg("-R")
        .arg(&source)
        .arg(&ws)
        .status()
        .unwrap();
    assert!(copied.success());
    let ws = ws.canonicalize().unwrap();
    let manifest = ws.join("crates/Cargo.toml");
    let (warm_cache, cold_cache) = (cache.join("warm"), cache.join("cold"));
    let first = tools
        .produce(&ws, &manifest, &warm_cache)
        .map_err(|e| e.describe())
        .unwrap();
    let first_fx = facts_of(&first.runs[0], "fx");
    assert!(has_renamed_door(&first_fx), "{first_fx}");
    let main = ws.join("crates/fx/src/main.rs");
    let text = std::fs::read_to_string(&main).unwrap();
    std::fs::write(&main, format!("{text}\n// edited\n")).unwrap();
    let warm = tools
        .produce(&ws, &manifest, &warm_cache)
        .map_err(|e| e.describe())
        .unwrap();
    let cold = tools
        .produce(&ws, &manifest, &cold_cache)
        .map_err(|e| e.describe())
        .unwrap();
    assert_eq!(facts_of(&first.runs[0], "fx"), first_fx);
    assert_ne!(facts_of(&warm.runs[0], "fx"), first_fx);
    for (w, c) in warm.runs.iter().zip(&cold.runs) {
        let (warm_fx, cold_fx) = (facts_of(w, "fx"), facts_of(c, "fx"));
        assert!(
            has_renamed_door(&warm_fx) && has_renamed_door(&cold_fx),
            "the warm and cold receipts must bind the written call in {}",
            w.config.cfg_name()
        );
        assert_eq!(warm_fx.lines().count(), cold_fx.lines().count());
    }
}
