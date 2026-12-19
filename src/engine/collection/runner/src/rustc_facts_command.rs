// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Sealed Cargo commands and the workspace metadata answers of one scan.

use serde_json::Value;
use std::path::Path;
use std::process::Command;

/// The variables that a sealed Cargo command can inherit without changing its compiler settings.
pub(crate) use crate::cargo_metadata::KEPT_ENV;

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
    let active = crate::cargo_metadata::private_temp_dir()
        .ok()
        .and_then(|dir| {
            Command::new("rustup")
                .args(["show", "active-toolchain"])
                .current_dir(dir.path())
                .output()
                .ok()
        });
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
    cmd.arg("--message-format=json")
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
