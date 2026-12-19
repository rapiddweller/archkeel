// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Single authoritative Cargo metadata reader (`cargo metadata`) (#2914).
//!
//! Owns every `cargo metadata` invocation in the repository:
//! - `--no-deps --offline --format-version 1` memoized per canonical `Cargo.toml` in a
//!   process-private empty temp dir (zero build scripts, zero network, zero TOML fallback).
//! - `resolve_metadata(root)` for the full `--all-features --locked` resolve graph used by
//!   `rustc_facts_members::outside_of`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "cargo_metadata_parse.rs"]
mod parse;

use archkeel_facts::cargo::{
    CargoCited, CargoMetadataSnapshot, CargoMetadataState, CargoWorkspace,
};
use parse::{slash, RawWorkspace};
use serde::Deserialize;
use serde_json::Value;

use crate::cargo_config;
use crate::repository::Root;

/// Environment variables inherited by sealed Cargo commands.
pub(crate) const KEPT_ENV: [&str; 4] = ["PATH", "HOME", "RUSTUP_HOME", "CARGO_HOME"];
const INSTALL_CARGO_ACTION: &str =
    "Install a Rust toolchain providing `cargo` on PATH (for example via rustup) and re-run the scan.";

#[derive(Clone, Debug)]
pub(crate) struct CargoMetadataError {
    pub(crate) cause: String,
    pub(crate) next_action: String,
}

impl CargoMetadataError {
    pub(crate) fn display(&self) -> String {
        format!("{}. Next action: {}", self.cause, self.next_action)
    }
}

pub(crate) struct CachedMetadata {
    pub(crate) value: Value,
    pub(crate) workspace: CargoWorkspace,
}

/// Memoized reader for `cargo metadata --no-deps --offline --format-version 1`.
#[derive(Default)]
pub(crate) struct CargoMetadata {
    #[cfg(test)]
    override_cmd: Option<(PathBuf, Vec<String>)>,
    answers: BTreeMap<PathBuf, Result<CachedMetadata, CargoMetadataError>>,
}

impl CargoMetadata {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Test-only helper for `rustc_facts::FactsTools::produce`, which stubs cargo via `rustup`.
    #[cfg(test)]
    pub(crate) fn for_rustup(rustup: &Path, channel: Option<&str>) -> Self {
        let prefix = channel
            .map(|ch| vec!["run".to_owned(), ch.to_owned(), "cargo".to_owned()])
            .unwrap_or_default();
        Self {
            override_cmd: channel.map(|_| (rustup.to_owned(), prefix)),
            answers: BTreeMap::new(),
        }
    }

    /// Read and cache metadata for canonical `manifest`, relativized against `repo_root`.
    pub(crate) fn read(
        &mut self,
        manifest: &Path,
        repo_root: Option<&Path>,
    ) -> Result<&CachedMetadata, &CargoMetadataError> {
        let key = manifest
            .canonicalize()
            .unwrap_or_else(|_| manifest.to_owned());
        #[cfg(test)]
        let override_cmd = self.override_cmd.clone();
        self.answers
            .entry(key.clone())
            .or_insert_with(|| {
                #[cfg(test)]
                if let Some((bin, args)) = override_cmd {
                    return query_manifest_cmd(bin.as_os_str(), &args, &key, repo_root);
                }
                query_manifest_cmd(std::ffi::OsStr::new("cargo"), &[], &key, repo_root)
            })
            .as_ref()
    }

    /// Build the typed [`CargoMetadataState`] attached to `RustSettings` for `scan_roots`.
    pub(crate) fn snapshot_for_roots(
        &mut self,
        root: &Root,
        scan_roots: &[String],
        excluded: &[String],
    ) -> CargoMetadataState {
        let real_root = root
            .path()
            .canonicalize()
            .unwrap_or_else(|_| root.path().to_owned());
        let manifests = match root_manifests(&real_root, scan_roots, excluded) {
            Ok(manifests) => manifests,
            Err(error) => {
                return CargoMetadataState::Unavailable {
                    cause: error.reason,
                    next_action: "Check the Git file inventory and re-run the scan.".to_owned(),
                }
            }
        };
        if manifests.is_empty() {
            return CargoMetadataState::Available(CargoMetadataSnapshot::default());
        }
        let (mut workspaces, mut seen_roots, mut manifest_rels) =
            (Vec::new(), BTreeSet::new(), BTreeSet::new());
        for manifest in &manifests {
            if manifest
                .strip_prefix(&real_root)
                .is_ok_and(|rel| manifest_rels.contains(&slash(rel)))
            {
                continue;
            }
            let cached = match self.read(manifest, Some(&real_root)) {
                Ok(cached) => cached,
                Err(error) => return unavailable_with_configs(root, &real_root, &manifests, error),
            };
            if !seen_roots.insert(cached.workspace.root_dir.clone()) {
                continue;
            }
            let ws = cached.workspace.clone();
            if let Some(rel) = ws.rel_dir.as_deref() {
                manifest_rels.insert(join_rel(rel, "Cargo.toml"));
            }
            manifest_rels.extend(
                ws.packages
                    .iter()
                    .filter_map(|p| p.dir.as_deref())
                    .map(|d| join_rel(d, "Cargo.toml")),
            );
            workspaces.push(ws);
        }
        let manifest_list: Vec<String> = manifest_rels.into_iter().collect();
        let mut unread_configs = Vec::new();
        let mut overrides = cargo_config::overrides(root, &manifest_list, &mut unread_configs);
        for ws in &workspaces {
            if ws.rel_dir.is_none() {
                overrides.all.get_or_insert_with(|| CargoCited {
                    rel: join_rel(&ws.root_dir, "Cargo.toml"),
                    line: 1,
                    excerpt: String::new(),
                    what: "A workspace manifest outside the scan root".to_owned(),
                });
            }
        }
        let lock_roots = workspaces
            .iter()
            .filter_map(|ws| ws.rel_dir.clone())
            .collect();
        let lock_files = cargo_config::lock_files(root, &lock_roots);
        let cargo_ver = self.active_cargo_version();
        CargoMetadataState::Available(CargoMetadataSnapshot {
            cargo_version: cargo_ver.ok(),
            workspaces,
            unread_configs,
            overrides,
            lock_files,
        })
    }

    fn active_cargo_version(&self) -> std::io::Result<String> {
        #[cfg(test)]
        if let Some((bin, _)) = &self.override_cmd {
            return cargo_version_string(bin.as_os_str(), private_temp_dir()?.path());
        }
        cargo_version()
    }
}

/// Full resolve graph (`--offline --locked --all-features`) from the workspace root; owns the sole
/// non-`--no-deps` `cargo metadata` invocation in the repository.
pub(crate) fn resolve_metadata(root: &Path) -> Option<Value> {
    let configs: String = root
        .ancestors()
        .flat_map(|d| [d.join(".cargo/config.toml"), d.join(".cargo/config")])
        .filter_map(|f| std::fs::read_to_string(f).ok())
        .collect();
    if configs.contains("env") || configs.contains('\\') {
        return None;
    }
    let mut cmd = sealed_cargo_cmd(std::ffi::OsStr::new("cargo"), root);
    cmd.args(["metadata", "--offline", "--locked"])
        .args(["--config", "build.rustc-wrapper=\"\""])
        .args(["--config", "build.rustc=\"rustc\""])
        .args(["--config", "build.rustc-workspace-wrapper=\"\""])
        .args(["--format-version", "1", "--all-features"]);
    if let Some(name) = active_toolchain() {
        cmd.env("RUSTUP_TOOLCHAIN", name);
    }
    let out = cmd.output().ok()?;
    out.status.success().then_some(())?;
    serde_json::from_slice(&out.stdout).ok()
}

pub(crate) fn active_toolchain() -> Option<String> {
    let dir = private_temp_dir().ok()?;
    let out = Command::new("rustup")
        .args(["show", "active-toolchain"])
        .current_dir(dir.path())
        .output()
        .ok()?;
    let name = String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_owned();
    (!name.is_empty()).then_some(name)
}

/// Create a process-private empty working directory removed automatically on drop.
pub(crate) fn private_temp_dir() -> Result<tempfile::TempDir, std::io::Error> {
    tempfile::Builder::new().prefix("archkeel-cargo-").tempdir()
}

fn sealed_cargo_cmd(cargo_bin: &std::ffi::OsStr, cwd: &Path) -> Command {
    let mut cmd = Command::new(cargo_bin);
    cmd.current_dir(cwd).env_clear().env("RUSTFLAGS", "");
    for name in KEPT_ENV {
        if let Some(value) = std::env::var_os(name) {
            cmd.env(name, value);
        }
    }
    cmd
}

type CargoEnvKey = (
    Option<std::ffi::OsString>,
    Option<std::ffi::OsString>,
    Option<std::ffi::OsString>,
);

fn cargo_env_key() -> CargoEnvKey {
    (
        std::env::var_os("PATH"),
        std::env::var_os("RUSTUP_HOME"),
        std::env::var_os("CARGO_HOME"),
    )
}

/// Version reported by `cargo --version` in a process-private empty directory.
///
/// Cache successful measurements per `(PATH, RUSTUP_HOME, CARGO_HOME)`. Retry after failure.
pub(crate) fn cargo_version() -> std::io::Result<String> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<BTreeMap<CargoEnvKey, String>>> =
        std::sync::OnceLock::new();
    let key = cargo_env_key();
    let cache = CACHE.get_or_init(Default::default);
    if let Ok(guard) = cache.lock() {
        if let Some(version) = guard.get(&key) {
            return Ok(version.clone());
        }
    }
    let temp = private_temp_dir()?;
    let version = cargo_version_string(std::ffi::OsStr::new("cargo"), temp.path())?;
    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, version.clone());
    }
    Ok(version)
}

// Keep every `Caused by:` line after the first error line: Cargo places the failing dependency
// name (e.g. `base-crate`) in an intermediate cause and the root reason in the innermost cause.
fn format_cargo_stderr(stderr: &str) -> String {
    let mut lines = stderr.lines().map(str::trim).filter(|l| !l.is_empty());
    let Some(first) = lines.next() else {
        return "no error output".to_owned();
    };
    let mut causes = Vec::new();
    while let Some(line) = lines.next() {
        if let Some(rest) = line.strip_prefix("Caused by:") {
            let rest = rest.trim();
            if !rest.is_empty() {
                causes.push(rest);
            } else if let Some(detail) = lines.next() {
                causes.push(detail);
            }
        }
    }
    if causes.is_empty() {
        first.to_owned()
    } else {
        format!("{first}; caused by: {}", causes.join("; "))
    }
}

fn cargo_version_string(cargo_bin: &std::ffi::OsStr, cwd: &Path) -> std::io::Result<String> {
    let out = sealed_cargo_cmd(cargo_bin, cwd).arg("--version").output()?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let line = stdout.lines().map(str::trim).find(|line| !line.is_empty());
    match (out.status.success(), line) {
        (true, Some(version)) => Ok(version.to_owned()),
        (false, _) => Err(std::io::Error::other(format!(
            "cargo --version exited {}",
            out.status
        ))),
        (true, None) => Err(std::io::Error::other("cargo --version returned no version")),
    }
}

#[cfg(test)]
fn query_manifest_with(
    cargo_bin: &std::ffi::OsStr,
    manifest: &Path,
    repo_root: Option<&Path>,
) -> Result<CachedMetadata, CargoMetadataError> {
    query_manifest_cmd(cargo_bin, &[], manifest, repo_root)
}

fn query_manifest_cmd(
    cargo_bin: &std::ffi::OsStr,
    prefix_args: &[String],
    manifest: &Path,
    repo_root: Option<&Path>,
) -> Result<CachedMetadata, CargoMetadataError> {
    let temp = private_temp_dir().map_err(|why| CargoMetadataError {
        cause: format!("could not create private temp dir for cargo metadata: {why}"),
        next_action: "Ensure the system temporary directory is writable and re-run.".to_owned(),
    })?;
    let out = sealed_cargo_cmd(cargo_bin, temp.path())
        .args(prefix_args)
        .args([
            "metadata",
            "--no-deps",
            "--offline",
            "--format-version",
            "1",
        ])
        .args(["--config", "build.rustc-wrapper=\"\""])
        .args(["--config", "build.rustc-workspace-wrapper=\"\""])
        .arg("--manifest-path")
        .arg(manifest)
        .output()
        .map_err(|why| CargoMetadataError {
            cause: if why.kind() == ErrorKind::NotFound {
                "cargo executable was not found on PATH".to_owned()
            } else {
                format!("cargo metadata did not start: {why}")
            },
            next_action: INSTALL_CARGO_ACTION.to_owned(),
        })?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let detail = format_cargo_stderr(&stderr);
        let version = if cargo_bin == std::ffi::OsStr::new("cargo") && prefix_args.is_empty() {
            cargo_version()
        } else {
            cargo_version_string(cargo_bin, temp.path())
        };
        let version = version.unwrap_or_else(|why| format!("cargo --version unavailable: {why}"));
        return Err(CargoMetadataError {
            cause: format!(
                "cargo metadata of {} failed ({version}): {detail}",
                manifest.display()
            ),
            next_action: "Upgrade cargo or fix the reported Cargo.toml error and re-run."
                .to_owned(),
        });
    }
    let value: Value = serde_json::from_slice(&out.stdout).map_err(|why| CargoMetadataError {
        cause: format!(
            "cargo metadata of {} returned invalid JSON: {why}",
            manifest.display()
        ),
        next_action: INSTALL_CARGO_ACTION.to_owned(),
    })?;
    let raw_ws = RawWorkspace::deserialize(&value).map_err(|why| CargoMetadataError {
        cause: format!(
            "cargo metadata of {} returned incomplete JSON: {why}",
            manifest.display()
        ),
        next_action: INSTALL_CARGO_ACTION.to_owned(),
    })?;
    Ok(CachedMetadata {
        value,
        workspace: raw_ws.into_workspace(repo_root),
    })
}

fn root_manifests(
    real_root: &Path,
    scan_roots: &[String],
    excluded: &[String],
) -> Result<BTreeSet<PathBuf>, crate::refusal::Refusal> {
    let mut manifests = BTreeSet::new();
    let roots: Vec<_> = scan_roots.iter().map(|r| real_root.join(r)).collect();
    for base in &roots {
        if let Some(path) = nearest_manifest(real_root, base).and_then(|m| m.canonicalize().ok()) {
            manifests.insert(path);
        }
    }
    // A standalone collector oracle can receive an unpacked snapshot without Git.
    #[cfg(any(test, feature = "oracle"))]
    if crate::git::root(real_root).is_err() {
        for base in &roots {
            collect_nested_manifests(base, &mut manifests);
        }
        return Ok(manifests);
    }
    for path in crate::git::project_manifests(real_root, &["**/Cargo.toml".to_owned()])? {
        let rel = Path::new(&path);
        if excluded.iter().any(|dir| rel.starts_with(dir)) {
            continue;
        }
        let file = real_root.join(rel);
        let in_scope = roots.iter().any(|base| {
            file.strip_prefix(base)
                .is_ok_and(|suffix| !suffix.iter().any(ignored_directory))
        });
        if in_scope && file.is_file() && file.canonicalize().is_ok_and(|real| real == file) {
            manifests.insert(file);
        }
    }
    Ok(manifests)
}

fn unavailable_with_configs(
    root: &Root,
    real_root: &Path,
    manifests: &BTreeSet<PathBuf>,
    error: &CargoMetadataError,
) -> CargoMetadataState {
    let rels: Vec<String> = manifests
        .iter()
        .filter_map(|p| p.strip_prefix(real_root).ok().map(slash))
        .collect();
    let mut cause = error.cause.clone();
    for problem in cargo_config::ancestor_configs(root, &rels).1 {
        cause.push_str("; ");
        cause.push_str(&problem.reason);
    }
    CargoMetadataState::Unavailable {
        cause,
        next_action: error.next_action.clone(),
    }
}

fn join_rel(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

pub(crate) fn nearest_manifest(repo_root: &Path, start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .take_while(|dir| dir.starts_with(repo_root))
        .map(|dir| dir.join("Cargo.toml"))
        .find(|path| path.is_file())
}

fn ignored_directory(name: &std::ffi::OsStr) -> bool {
    matches!(
        name.to_str(),
        Some(".git" | "target" | "node_modules" | ".venv" | "venv" | "dist")
    )
}

#[cfg(any(test, feature = "oracle"))]
fn collect_nested_manifests(dir: &Path, out: &mut BTreeSet<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_dir() && !ignored_directory(&entry.file_name()) {
            collect_nested_manifests(&entry.path(), out);
        } else if ft.is_file() && entry.file_name() == "Cargo.toml" {
            out.insert(entry.path());
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/cargo_metadata_tests.rs"]
mod tests;
