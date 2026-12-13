// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Sealed Cargo commands and the workspace metadata answers of one scan.

use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The variables that a sealed Cargo command can inherit without changing its compiler settings.
pub(crate) const KEPT_ENV: [&str; 4] = ["PATH", "HOME", "RUSTUP_HOME", "CARGO_HOME"];

pub(crate) struct WorkspaceMetadata<'a> {
    rustup: &'a Path,
    channel: Option<&'a str>,
    answers: BTreeMap<PathBuf, Result<Vec<u8>, String>>,
}

impl<'a> WorkspaceMetadata<'a> {
    pub(crate) fn new(rustup: &'a Path, channel: Option<&'a str>) -> Self {
        Self {
            rustup,
            channel,
            answers: BTreeMap::new(),
        }
    }

    /// Keep one answer per canonical manifest, including refusals.
    pub(crate) fn read(&mut self, manifest: &Path) -> Result<&[u8], &str> {
        self.answers
            .entry(manifest.to_owned())
            .or_insert_with(|| query_members(self.rustup, self.channel, manifest))
            .as_deref()
            .map_err(String::as_str)
    }
}

fn query_members(rustup: &Path, channel: Option<&str>, manifest: &Path) -> Result<Vec<u8>, String> {
    let channel = channel.ok_or("the compiler driver has no toolchain pin")?;
    // The member query must work without running build code or reading the repository's Cargo config.
    let out = sealed(rustup, channel, "metadata")
        .args(["--format-version", "1", "--no-deps", "--locked"])
        .args(["--config", "build.rustc-workspace-wrapper=\"\""])
        .arg("--manifest-path")
        .arg(manifest)
        .current_dir(std::env::temp_dir())
        .output()
        .map_err(|why| format!("cargo metadata did not start: {why}"))?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let first = stderr
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("");
    Err(format!(
        "cargo metadata of {} failed: {first}",
        manifest.display()
    ))
}

/// An empty `RUSTFLAGS` beats flags in the repository's Cargo configuration.
pub(super) fn sealed(rustup: &Path, channel: &str, subcommand: &str) -> Command {
    let mut cmd = Command::new(rustup);
    cmd.args(["run", channel, "cargo", subcommand, "--offline"]);
    cmd.args(["--config", "build.rustflags=[]"]);
    cmd.args(["--config", "build.rustc-wrapper=\"\""]);
    cmd.args(["--config", "build.rustc=\"rustc\""]);
    cmd.args(["--config", "build.incremental=false"]);
    cmd.env_clear().env("RUSTFLAGS", "");
    for name in KEPT_ENV {
        if let Some(value) = std::env::var_os(name) {
            cmd.env(name, value);
        }
    }
    cmd
}

/// A Cargo command with a clean environment. The `--config` flags beat a config file for a string key, so a config of the
/// repository cannot name the compiler (`build.rustc`, `build.rustc-wrapper`), but its `[patch]` stays. An array key
/// (`build.rustflags`) is not replaced: Cargo appends the arrays of all sources, so the `--cfg` flags of the repository
/// still apply. The dep-info proof allows for this (`has_cfg`).
/// `RUSTUP_TOOLCHAIN` is the default toolchain: a `rust-toolchain.toml` of the repository cannot install another one.
fn sealed_cargo(subcommand: &str, cwd: &Path) -> Command {
    let mut cmd = Command::new("cargo");
    cmd.arg(subcommand).args(["--offline", "--locked"]);
    cmd.args(["--config", "build.rustc-wrapper=\"\""]);
    cmd.args(["--config", "build.rustc=\"rustc\""]);
    // Cargo runs the workspace wrapper while it probes rustc, also for `cargo metadata`.
    cmd.args(["--config", "build.rustc-workspace-wrapper=\"\""]);
    cmd.current_dir(cwd).env_clear();
    for name in KEPT_ENV {
        if let Some(value) = std::env::var_os(name) {
            cmd.env(name, value);
        }
    }
    let active = Command::new("rustup")
        .args(["show", "active-toolchain"])
        .current_dir(std::env::temp_dir())
        .output()
        .ok();
    let toolchain = active.map(|o| {
        String::from_utf8_lossy(&o.stdout)
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_owned()
    });
    if let Some(name) = toolchain.filter(|n| !n.is_empty()) {
        cmd.env("RUSTUP_TOOLCHAIN", name);
    }
    cmd
}

/// The text of each `.cargo/config(.toml)` from `root` upwards.
fn config_texts(root: &Path) -> String {
    let files = root
        .ancestors()
        .flat_map(|d| [d.join(".cargo/config.toml"), d.join(".cargo/config")]);
    files
        .filter_map(|f| std::fs::read_to_string(f).ok())
        .collect()
}

/// `cargo metadata` with the resolve graph, from the workspace root. It runs no build script. `--locked` keeps Cargo from
/// writing a `Cargo.lock` into the scanned repository: without a lock file this gives `None`.
pub(super) fn resolve_metadata(root: &Path) -> Option<Value> {
    // A config with an `[env]` table can set `PATH`, `RUSTUP_HOME` or a library path for the `rustc` that Cargo starts
    // to probe the host: no flag turns that table off. Such a repository is not resolved here (the fallback holds).
    // A backslash can write the key in an escape (`\u0065nv`), so such a config is not trusted either.
    let configs = config_texts(root);
    if configs.contains("env") || configs.contains('\\') {
        return None;
    }
    let mut cmd = sealed_cargo("metadata", root);
    // All features: an optional dependency that a feature enables is a possible edge.
    let out = cmd
        .args(["--format-version", "1", "--all-features"])
        .output()
        .ok()?;
    out.status.success().then_some(())?;
    serde_json::from_slice(&out.stdout).ok()
}

/// `cargo check --message-format=json` of the packages with these ids, into `target`. It runs the build scripts and
/// the procedural macros of their dependencies: the caller needs the permission of the operator (AD-1130).
pub(super) fn check_json(
    root: &Path,
    ids: &[String],
    target: &Path,
    release: bool,
) -> Option<String> {
    let mut cmd = sealed_cargo("check", root);
    cmd.args(["--message-format=json", "--all-targets"])
        .args(release.then_some("--release"))
        .env("CARGO_TARGET_DIR", target);
    for id in ids {
        cmd.args(["-p", id]);
    }
    let out = cmd.output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}
