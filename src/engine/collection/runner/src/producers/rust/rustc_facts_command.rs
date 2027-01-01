// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Sealed Cargo commands and the workspace metadata answers of one scan.

use std::path::Path;
use std::process::Command;

use crate::cargo_metadata::apply_kept_env;

/// An empty `RUSTFLAGS` beats flags in the repository's Cargo configuration.
pub(super) fn sealed(rustup: &Path, channel: &str, subcommand: &str) -> Command {
    let mut cmd = Command::new(rustup);
    cmd.args(["run", channel, "cargo", subcommand, "--offline"]);
    cmd.args(["--config", "build.rustflags=[]"]);
    cmd.args(["--config", "build.rustc-wrapper=\"\""]);
    cmd.args(["--config", "build.rustc=\"rustc\""]);
    cmd.args(["--config", "build.incremental=false"]);
    cmd.env_clear().env("RUSTFLAGS", "");
    apply_kept_env(&mut cmd);
    cmd
}

/// `cargo check --message-format=json` of the packages with these ids, into `target`. It runs the build scripts and
/// the procedural macros of their dependencies: the caller needs the permission of the operator (AD-1130).
pub(super) fn check_json(
    root: &Path,
    ids: &[String],
    target: &Path,
    release: bool,
) -> Option<String> {
    let mut cmd = crate::cargo_metadata::sealed_cargo("check", root);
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
