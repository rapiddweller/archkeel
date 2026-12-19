// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Single authoritative Cargo manifest reader (`cargo metadata --no-deps`) (#2914).
//!
//! Runs `cargo metadata --no-deps --offline --format-version 1` once per unique canonical
//! `Cargo.toml` inside a process-private empty temporary directory, with no build scripts,
//! no network access, and no TOML fallback.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "cargo_metadata_parse.rs"]
mod parse;

use archkeel_facts::cargo::{CargoMetadataSnapshot, CargoMetadataState, CargoWorkspace};
use serde_json::Value;

use crate::cargo_config;
use crate::repository::Root;
use parse::{parse_workspace, relativize_workspace};

/// The variables that a sealed Cargo command can inherit without changing its compiler settings.
pub(crate) const KEPT_ENV: [&str; 4] = ["PATH", "HOME", "RUSTUP_HOME", "CARGO_HOME"];

/// Next action shown when `cargo` cannot be executed or rejects a manifest.
const INSTALL_CARGO_ACTION: &str =
    "Install a Rust toolchain providing `cargo` on PATH (for example via rustup) and re-run the scan.";

/// Cached error from running `cargo metadata`.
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

/// One memoized `cargo metadata --no-deps` answer for a canonical `Cargo.toml`.
pub(crate) struct CachedMetadata {
    pub(crate) raw: Vec<u8>,
    pub(crate) value: Value,
    pub(crate) workspace: CargoWorkspace,
}

/// Memoized reader for `cargo metadata --no-deps --offline --format-version 1`.
///
/// One instance is shared across project detection, workspace membership, Rust collection,
/// and entry-point extraction so each unique canonical manifest is queried at most once.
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

    /// Test-only helper for `rustc_facts::FactsTools::produce`, which intercepts cargo via a stub `rustup`.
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

    /// Read and cache metadata for the canonical manifest `manifest`, scoped relative to `repo_root`.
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
                query_manifest(&key, repo_root)
            })
            .as_ref()
    }

    /// Read only the raw JSON bytes (for `rustc_facts` compatibility inside `runner`).
    pub(crate) fn read_bytes(&mut self, manifest: &Path) -> Result<&[u8], String> {
        self.read(manifest, None)
            .map(|cached| cached.raw.as_slice())
            .map_err(CargoMetadataError::display)
    }

    /// Build the typed [`CargoMetadataState`] attached to `RustSettings` for `scan_roots`.
    pub(crate) fn snapshot_for_roots(
        &mut self,
        root: &Root,
        scan_roots: &[String],
    ) -> CargoMetadataState {
        let real_root = root
            .path()
            .canonicalize()
            .unwrap_or_else(|_| root.path().to_owned());
        let mut manifests = BTreeSet::new();
        for scan_root in scan_roots {
            let trimmed = scan_root.trim_end_matches('/');
            let base = if trimmed.is_empty() || trimmed == "." {
                real_root.clone()
            } else {
                real_root.join(trimmed)
            };
            if let Some(canon) =
                nearest_manifest(&real_root, &base).and_then(|m| m.canonicalize().ok())
            {
                manifests.insert(canon);
            } else {
                collect_nested_manifests(&base, &mut manifests);
            }
        }
        if manifests.is_empty() {
            return CargoMetadataState::Available(CargoMetadataSnapshot::default());
        }
        let mut workspaces = Vec::new();
        let mut seen_roots = BTreeSet::new();
        let mut member_manifest_rels = BTreeSet::new();
        for manifest in &manifests {
            let cached = match self.read(manifest, Some(&real_root)) {
                Ok(cached) => cached,
                Err(error) => {
                    return unavailable_with_configs(root, &real_root, scan_roots, error);
                }
            };
            if !seen_roots.insert(cached.workspace.root_dir.clone()) {
                continue;
            }
            let mut workspace = cached.workspace.clone();
            relativize_workspace(&mut workspace, &real_root);
            if let Some(root_rel) = workspace.rel_dir.as_deref() {
                member_manifest_rels.insert(join_rel(root_rel, "Cargo.toml"));
            }
            member_manifest_rels.extend(
                workspace
                    .packages
                    .iter()
                    .filter_map(|pkg| pkg.dir.as_deref())
                    .map(|dir| join_rel(dir, "Cargo.toml")),
            );
            workspaces.push(workspace);
        }
        let manifest_list: Vec<String> = member_manifest_rels.into_iter().collect();
        let unread_configs = cargo_config::unread_configs(root, &manifest_list);
        let mut overrides = cargo_config::overrides(root, &manifest_list);
        for ws in &workspaces {
            if ws.rel_dir.is_none() {
                overrides
                    .all
                    .get_or_insert_with(|| archkeel_facts::cargo::CargoCited {
                        rel: join_rel(&ws.root_dir, "Cargo.toml"),
                        line: 1,
                        excerpt: String::new(),
                        what: "A workspace manifest outside the scan root".to_owned(),
                    });
            }
        }
        let lock_roots: BTreeSet<String> = workspaces
            .iter()
            .filter_map(|ws| ws.rel_dir.clone())
            .collect();
        let lock_files = cargo_config::lock_files(root, &lock_roots);
        CargoMetadataState::Available(CargoMetadataSnapshot {
            workspaces,
            unread_configs,
            overrides,
            lock_files,
        })
    }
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

fn cargo_version_string(cargo_bin: &std::ffi::OsStr, cwd: &Path) -> String {
    match sealed_cargo_cmd(cargo_bin, cwd).arg("--version").output() {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let line = stdout.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
            if out.status.success() && !line.is_empty() {
                line.trim().to_owned()
            } else {
                format!("cargo --version exited {}", out.status)
            }
        }
        Err(why) => format!("cargo --version unavailable: {why}"),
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

fn query_manifest(
    manifest: &Path,
    repo_root: Option<&Path>,
) -> Result<CachedMetadata, CargoMetadataError> {
    query_manifest_cmd(std::ffi::OsStr::new("cargo"), &[], manifest, repo_root)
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
        .map_err(|why| {
            let detail = if why.kind() == ErrorKind::NotFound {
                "cargo executable was not found on PATH".to_owned()
            } else {
                format!("cargo metadata did not start: {why}")
            };
            CargoMetadataError {
                cause: detail,
                next_action: INSTALL_CARGO_ACTION.to_owned(),
            }
        })?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let first = stderr
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("no error output")
            .trim();
        let version = cargo_version_string(cargo_bin, temp.path());
        return Err(CargoMetadataError {
            cause: format!(
                "cargo metadata of {} failed ({version}): {first}",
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
    let workspace = parse_workspace(&value, repo_root).map_err(|why| CargoMetadataError {
        cause: format!(
            "cargo metadata of {} returned incomplete JSON: {why}",
            manifest.display()
        ),
        next_action: INSTALL_CARGO_ACTION.to_owned(),
    })?;
    Ok(CachedMetadata {
        raw: out.stdout,
        value,
        workspace,
    })
}

fn join_rel(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

/// Find the nearest `Cargo.toml` at or above `start`, stopping at `repo_root`.
fn nearest_manifest(repo_root: &Path, start: &Path) -> Option<PathBuf> {
    let mut dir = if start.is_file() {
        start.parent()?.to_owned()
    } else {
        start.to_owned()
    };
    loop {
        let manifest = dir.join("Cargo.toml");
        if manifest.is_file() {
            return Some(manifest);
        }
        if dir == repo_root || !dir.pop() {
            return None;
        }
    }
}

/// Collect `Cargo.toml` files below `dir`, skipping build output and VCS directories.
fn collect_nested_manifests(dir: &Path, out: &mut BTreeSet<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !matches!(
                name.as_ref(),
                ".git" | "target" | "node_modules" | ".venv" | "venv" | "dist"
            ) {
                collect_nested_manifests(&path, out);
            }
        } else if file_type.is_file() && entry.file_name() == "Cargo.toml" {
            if let Ok(canon) = path.canonicalize() {
                out.insert(canon);
            }
        }
    }
}

fn unavailable_with_configs(
    root: &Root,
    real_root: &Path,
    scan_roots: &[String],
    error: &CargoMetadataError,
) -> CargoMetadataState {
    let mut cause = error.cause.clone();
    for problem in unread_configs_under_roots(root, real_root, scan_roots) {
        cause.push_str("; ");
        cause.push_str(&problem.reason);
    }
    CargoMetadataState::Unavailable {
        cause,
        next_action: error.next_action.clone(),
    }
}

/// Collect unparseable `.cargo/config(.toml)` files under `scan_roots` without parsing `Cargo.toml`.
fn unread_configs_under_roots(
    root: &Root,
    real_root: &Path,
    scan_roots: &[String],
) -> Vec<archkeel_facts::cargo::CargoProblem> {
    let mut manifests = BTreeSet::new();
    for scan_root in scan_roots {
        let trimmed = scan_root.trim_end_matches('/');
        let base = if trimmed.is_empty() || trimmed == "." {
            real_root.to_owned()
        } else {
            real_root.join(trimmed)
        };
        collect_nested_manifests(&base, &mut manifests);
    }
    let rels: Vec<String> = manifests
        .into_iter()
        .filter_map(|path| {
            path.strip_prefix(real_root)
                .ok()
                .map(|rel| rel.to_string_lossy().replace('\\', "/"))
        })
        .collect();
    cargo_config::unread_configs(root, &rels)
}

#[cfg(test)]
#[path = "../tests/unit/cargo_metadata_tests.rs"]
mod tests;
