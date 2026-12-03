// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The bound inputs of a compiler run and the Cargo command that starts it.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::rustc_facts_members::{Members, KEPT_ENV};

pub(super) struct Job<'a> {
    pub(super) rustup: &'a Path,
    pub(super) channel: &'a str,
    pub(super) manifest: &'a Path,
    pub(super) driver: &'a Path,
    pub(super) root: &'a str,
    pub(super) driver_sha256: &'a str,
    pub(super) lock_sha256: &'a str,
    pub(super) identity: &'a str,
    pub(super) work: &'a Path,
    pub(super) published: &'a Path,
    pub(super) donors: Vec<PathBuf>,
    pub(super) members: &'a Members,
    pub(super) excludes_tests: bool,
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
