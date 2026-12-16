// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: `rustc_facts_indirect.rs`. The real compiler runs these sequences of the `default`
// configuration and prints one line for each step. Run: `make rustc-facts-e2e`, or
// `cargo test -p archkeel-collect --lib -- --ignored --nocapture cache_sequence`.

use super::{real_tools, REAL};
use crate::rustc_facts::tests::{scratch, work_dirs};
use crate::rustc_facts::{channel, produce_for_scan};
use crate::rustc_facts_command::WorkspaceMetadata;
use archkeel_facts::type_reach::{CompilerReceipts, Config};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Compare written and analysis-only requests with the same production scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Discovery,
    IncludeTests,
    Verification,
}

struct Workspace {
    dir: PathBuf,
    cache: PathBuf,
    // The scratch directories are removed when the guards drop.
    _guards: [crate::repository::tests::Scratch; 2],
}

impl Workspace {
    fn new(name: &str) -> Self {
        let (root, store) = (
            scratch(&format!("{name}-workspace")),
            scratch(&format!("{name}-cache")),
        );
        let dir = root.canonicalize().unwrap();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"sequence_probe\"\nversion = \"0.0.0\"\nedition = \"2021\"\nbuild = \"build.rs\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("Cargo.lock"),
            "version = 4\n\n[[package]]\nname = \"sequence_probe\"\nversion = \"0.0.0\"\n",
        )
        .unwrap();
        // A file named `slow` makes the build script wait, so a test can stop the run in the middle.
        std::fs::write(
            dir.join("build.rs"),
            "fn main() { if std::path::Path::new(\"slow\").exists() { std::thread::sleep(std::time::Duration::from_secs(8)); } }\n",
        )
        .unwrap();
        let this = Self {
            cache: store.canonicalize().unwrap(),
            dir,
            _guards: [root, store],
        };
        this.edit(1);
        this
    }

    fn edit(&self, value: u8) {
        let text = format!("pub fn value(f: fn() -> u8) -> u8 {{ f() + {value} }}\n");
        std::fs::write(self.dir.join("src/lib.rs"), text).unwrap();
    }

    /// The work directory that the last run used: more than one exists after a root change.
    fn analysis(&self) -> PathBuf {
        let mut dirs = work_dirs(&self.cache);
        dirs.sort_by_key(|dir| {
            std::fs::metadata(dir.join("last-used"))
                .and_then(|meta| meta.modified())
                .ok()
        });
        dirs.pop().unwrap().join("indirect-analysis/default")
    }

    /// The same sources and the same cache below another absolute path, as a second worktree.
    fn at_other_root(&self, name: &str) -> Self {
        let root = scratch(&format!("{name}-workspace"));
        let dir = root.canonicalize().unwrap();
        for file in [
            "Cargo.toml",
            "Cargo.lock",
            "build.rs",
            "src/lib.rs",
            "src/note.txt",
        ] {
            if self.dir.join(file).is_file() {
                std::fs::create_dir_all(dir.join(file).parent().unwrap()).unwrap();
                std::fs::copy(self.dir.join(file), dir.join(file)).unwrap();
            }
        }
        Self {
            dir,
            cache: self.cache.clone(),
            _guards: [root, scratch(&format!("{name}-unused"))],
        }
    }

    fn produce(&self, mode: Mode) -> Result<CompilerReceipts, String> {
        let tools = real_tools();
        let manifest = self.dir.join("Cargo.toml");
        let published = crate::rustc_facts_cache::receipt_dir(&self.cache).unwrap();
        let mut metadata = WorkspaceMetadata::new(&tools.rustup, channel());
        let written = match mode {
            Mode::Discovery => Some(true),
            Mode::IncludeTests => Some(false),
            Mode::Verification => None,
        };
        let (receipts, failure) = produce_for_scan(
            &tools,
            &self.dir,
            &manifest,
            &self.cache,
            &published,
            (written, false),
            &mut metadata,
        )
        .map_err(|why| why.describe())?;
        failure.map_or(Ok(receipts), |why| Err(why.describe()))
    }
}

fn compact(path: &Path) -> String {
    std::fs::read_to_string(path).map_or_else(|_| "none".to_owned(), |text| text.trim().to_owned())
}

/// The index without the receipt hashes, as the sequence line shows it.
fn index_line(base: &Path) -> String {
    let text = compact(&base.join("raw.index"));
    serde_json::from_str::<serde_json::Value>(&text).map_or(text, |mut value| {
        let units = value["receipts"].as_object().map_or(0, |map| map.len());
        value["receipts"] = serde_json::json!(format!("{units} hashes"));
        value.to_string()
    })
}

fn count(base: &Path, needle: &str) -> usize {
    compact(&base.join("cargo.log")).matches(needle).count()
}

/// The names and modification times of the receipt files: a reused receipt keeps its time.
fn stamps(base: &Path) -> Vec<(String, Option<std::time::SystemTime>)> {
    let mut found: Vec<_> = std::fs::read_dir(base.join("raw"))
        .map(|entries| {
            entries
                .map(|entry| {
                    let entry = entry.unwrap();
                    let time = entry.metadata().and_then(|meta| meta.modified()).ok();
                    (entry.file_name().into_string().unwrap(), time)
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

/// One line for one step: the numbers that the acceptance table needs. The step is `reused` when each
/// receipt file keeps its name and time, and Cargo started no compiler (no `Checking` line; Cargo
/// replays the stored output of a fresh unit, so a `completed unit` line proves nothing).
fn step(label: &str, workspace: &Workspace, mode: Mode, before: &str) -> (bool, usize) {
    let work = workspace.cache.join(crate::rustc_facts_cache::WORK_DIR);
    let earlier = work.is_dir().then(|| stamps(&workspace.analysis()));
    let started = Instant::now();
    let made = workspace.produce(mode).unwrap();
    let seconds = started.elapsed().as_secs_f64();
    let base = workspace.analysis();
    let compiled = count(&base, "Checking ") + count(&base, "Compiling ");
    let (complete, units) = default_run(&made);
    let listed = units.len();
    let same = earlier.is_some_and(|old| !old.is_empty() && old == stamps(&base));
    let reused = same && compiled == 0;
    eprintln!(
        "SEQ {label}: mode={mode:?} decision={} compiler_starts={compiled} cargo_runs={} \
         coverage_complete={complete} units_listed={listed} seconds={seconds:.1}\n    index before: {before}\n    index after:  {}",
        if reused { "reused" } else { "rebuilt" },
        count(&base, "Finished"),
        index_line(&base),
    );
    (reused, listed)
}

fn run_sequence(name: &str, modes: &[Mode]) -> Vec<bool> {
    let workspace = Workspace::new(name);
    let mut reused = Vec::new();
    let mut before = "none".to_owned();
    for (index, mode) in modes.iter().enumerate() {
        let (hit, _) = step(
            &format!("{name} step {}", index + 1),
            &workspace,
            *mode,
            &before,
        );
        reused.push(hit);
        before = index_line(&workspace.analysis());
    }
    reused
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn cache_sequence_discovery_then_discovery() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let reused = run_sequence("dd", &[Mode::Discovery, Mode::Discovery]);
    assert_eq!(reused, [false, true]);
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn cache_sequence_verification_then_verification() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let reused = run_sequence("vv", &[Mode::Verification, Mode::Verification]);
    assert_eq!(reused, [false, true]);
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn cache_sequence_separates_test_inclusive_receipts() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let workspace = Workspace::new("scope");
    let with_tests = workspace.produce(Mode::IncludeTests).unwrap();
    let production = workspace.produce(Mode::Discovery).unwrap();
    assert_eq!(work_dirs(&workspace.cache).len(), 2);
    let has_tests = |receipts: &CompilerReceipts| {
        receipts
            .runs
            .iter()
            .flat_map(|run| &run.units)
            .any(|unit| unit.ends_with("-test"))
    };
    assert!(has_tests(&with_tests));
    assert!(!production.runs.is_empty() && !has_tests(&production));
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn cache_sequence_mode_change() {
    use Mode::{Discovery, Verification};
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let reused = run_sequence("dvd", &[Discovery, Verification, Discovery]);
    // One run of written facts serves the Verification step and the next Discovery step.
    assert_eq!(reused, [false, true, true]);
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn cache_sequence_verification_then_discovery() {
    use Mode::{Discovery, Verification};
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let reused = run_sequence("vd", &[Verification, Discovery, Verification]);
    // Receipts without written facts do not cover Discovery; the new receipts then serve both modes.
    assert_eq!(reused, [false, false, true]);
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn cache_sequence_source_change() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let workspace = Workspace::new("edit");
    step("edit step 1", &workspace, Mode::Verification, "none");
    let before = index_line(&workspace.analysis());
    workspace.edit(2);
    step(
        "edit step 2 (one line changed)",
        &workspace,
        Mode::Verification,
        &before,
    );
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn cache_sequence_interrupted_run() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let workspace = Workspace::new("kill");
    step("kill step 1", &workspace, Mode::Verification, "none");
    let before = index_line(&workspace.analysis());
    std::fs::write(workspace.dir.join("slow"), "").unwrap();
    workspace.edit(2);
    let cache = workspace.cache.display().to_string();
    let killer = std::thread::spawn(move || stop_run(&cache));
    step(
        "kill step 2 (run stopped)",
        &workspace,
        Mode::Verification,
        &before,
    );
    eprintln!(
        "SEQ kill stopped (cargo pid, script pid): {:?}",
        killer.join().unwrap()
    );
    let base = workspace.analysis();
    let raw = base.join("raw");
    let names: Vec<_> = std::fs::read_dir(&raw)
        .map(|entries| {
            entries
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect()
        })
        .unwrap_or_default();
    eprintln!(
        "SEQ kill raw after the stop: {names:?}; index: {}",
        index_line(&base)
    );
    std::fs::remove_file(workspace.dir.join("slow")).unwrap();
    step(
        "kill step 3",
        &workspace,
        Mode::Verification,
        &index_line(&base),
    );
}

/// The default run of the receipts: whether it is complete, and the names of its units.
fn default_run(receipts: &CompilerReceipts) -> (bool, Vec<String>) {
    let run = receipts
        .analysis
        .runs
        .iter()
        .find(|run| run.run.config == Config::Default)
        .unwrap();
    (run.complete, run.run.units.clone())
}

fn raw_files(base: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(base.join("raw"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".jsonl"))
        .collect();
    names.sort_unstable();
    names
}

/// A removed target leaves an orphan receipt. The code drops it: a cache miss removes `raw`, so the next
/// run is complete and `raw` holds one receipt for each unit that Cargo reports. The configuration does not
/// stay UNKNOWN (liveness).
#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn cache_sequence_target_removed() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let workspace = Workspace::new("target");
    std::fs::create_dir_all(workspace.dir.join("src/bin")).unwrap();
    let bin = workspace.dir.join("src/bin/old.rs");
    std::fs::write(&bin, "fn main() {}\n").unwrap();
    let (complete, with_bin) = default_run(&workspace.produce(Mode::Verification).unwrap());
    assert!(complete);
    assert!(with_bin.len() >= 2, "{with_bin:?}");
    std::fs::remove_file(&bin).unwrap();
    let (complete, without_bin) = default_run(&workspace.produce(Mode::Verification).unwrap());
    assert!(
        complete,
        "the removed target left the run incomplete: {without_bin:?}"
    );
    assert_eq!(without_bin.len(), with_bin.len() - 1, "{without_bin:?}");
    let files = raw_files(&workspace.analysis());
    let mut units: Vec<_> = without_bin
        .iter()
        .map(|unit| format!("{unit}.jsonl"))
        .collect();
    units.sort_unstable();
    assert_eq!(files, units, "an orphan receipt stayed in raw");
}

#[test]
#[ignore = "needs the pinned toolchain with rustc-dev; run `make rustc-facts-e2e`"]
fn cache_sequence_other_root() {
    let _one = REAL.lock().unwrap_or_else(|e| e.into_inner());
    for mode in [Mode::Verification, Mode::Discovery] {
        other_root(mode);
    }
}

fn other_root(mode: Mode) {
    let first = Workspace::new(&format!("rootA-{mode:?}"));
    // Code that reads its own path: a receipt of this code can differ between two roots.
    std::fs::write(first.dir.join("src/note.txt"), "note").unwrap();
    std::fs::write(
        first.dir.join("src/lib.rs"),
        "pub const MANIFEST: &str = env!(\"CARGO_MANIFEST_DIR\");\n\
         pub const TEXT: &str = include_str!(\"note.txt\");\n\
         pub fn here() -> &'static str { file!() }\n\
         pub fn value(f: fn() -> u8) -> u8 { f() + 1 }\n",
    )
    .unwrap();
    step("root step 1 (root A)", &first, mode, "none");
    let a = first.analysis();
    let second = first.at_other_root(&format!("rootB-{mode:?}"));
    step("root step 2 (root B, same sources)", &second, mode, "none");
    let b = second.analysis();
    let header = |base: &Path| {
        let raw = base.join("raw");
        let file = std::fs::read_dir(raw)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.extension().is_some_and(|x| x == "jsonl"))
            .unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        (
            file.file_name().unwrap().to_string_lossy().into_owned(),
            text.lines().next().unwrap().to_owned(),
        )
    };
    // Compare every receipt file of the two roots, byte for byte.
    let files = |base: &Path| -> std::collections::BTreeMap<String, String> {
        std::fs::read_dir(base.join("raw"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .map(|p| {
                (
                    p.file_name().unwrap().to_string_lossy().into_owned(),
                    std::fs::read_to_string(&p).unwrap(),
                )
            })
            .collect()
    };
    let (left, right) = (files(&a), files(&b));
    eprintln!(
        "SEQ root receipt names equal: {}",
        left.keys().eq(right.keys())
    );
    for (name, text) in &left {
        let other = right.get(name).map_or("", String::as_str);
        let differing: Vec<_> = text
            .lines()
            .zip(other.lines())
            .filter(|(x, y)| x != y)
            .map(|(x, _)| x.chars().take(160).collect::<String>())
            .collect();
        eprintln!(
            "SEQ root receipt {name}: {} bytes, equal={}, differing rows={} {:?}",
            text.len(),
            text == other,
            differing.len(),
            differing
        );
    }
    eprintln!("SEQ root work dirs: A={} B={}", a.display(), b.display());
    eprintln!("SEQ root receipt A: {:?}", header(&a));
    eprintln!("SEQ root receipt B: {:?}", header(&b));
    eprintln!(
        "SEQ root work identity A: {}\n    B: {}",
        compact(
            &a.parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("identity.sha256")
        ),
        compact(
            &b.parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("identity.sha256")
        ),
    );
}

/// Stop the compiler run of the build script by PID: its Cargo parent first, then the script itself.
fn stop_run(cache: &str) -> Vec<(String, String)> {
    let deadline = Instant::now() + std::time::Duration::from_secs(120);
    while Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(50));
        let list = std::process::Command::new("ps")
            .args(["-axo", "pid=,ppid=,command="])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&list.stdout).into_owned();
        if let Some(found) = text.lines().find_map(|line| stop_script(line, cache)) {
            return vec![found];
        }
    }
    Vec::new()
}

fn stop_script(line: &str, cache: &str) -> Option<(String, String)> {
    let mut fields = line.split_whitespace();
    let (pid, parent) = (fields.next()?, fields.next()?);
    let ours = line.contains(cache)
        && line.contains("indirect-analysis/default/target")
        && line.contains("build-script-build");
    ours.then(|| {
        let _ = std::process::Command::new("kill")
            .args(["-9", parent])
            .status();
        let _ = std::process::Command::new("kill")
            .args(["-9", pid])
            .status();
        (parent.to_owned(), pid.to_owned())
    })
}
