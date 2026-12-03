// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The pinned Cargo command and the workspace metadata answers of one scan.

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
