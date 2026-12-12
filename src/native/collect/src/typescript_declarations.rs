// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The declaration provider of a TypeScript project (AD-3420).
//!
//! The contract, export query or code index selects the surface. The operator allows
//! the run with one process-environment switch (`ARCHKEEL_ALLOW_TYPESCRIPT=1`), as AD-1130 does for
//! the Rust compiler facts. The provider script runs the `typescript` package of the project with a
//! cleared environment, a timeout and an output limit. Its document is admitted as Facts symbol
//! records. What the compiler cannot prove stays a gap. Nothing is guessed.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::typescript_declarations_facts::Document;
use archkeel_facts::envelope::{FileFact, Reply};

/// The operator switch. The repository can not set it (AD-1130).
pub(crate) const ALLOW_TYPESCRIPT: &str = "ARCHKEEL_ALLOW_TYPESCRIPT";
const NOT_ALLOWED: &str = "not_allowed: TypeScript declarations not allowed by the operator";
const SCRIPT: &str = include_str!("../../typescript/provider/provider.cjs");

pub(crate) enum Purpose {
    Exports,
    Verification,
    CodeIndex(String),
}

impl Ask {
    pub(crate) fn new(tsconfig: &str, purpose: Purpose) -> Self {
        Self {
            tsconfig: tsconfig.to_owned(),
            purpose,
            timeout: Duration::from_secs(120),
            output_limit: 64 << 20,
        }
    }
}

pub(crate) fn allowed() -> bool {
    std::env::var_os(ALLOW_TYPESCRIPT).is_some_and(|value| value == "1")
}

/// The selected compiler surface and the limits of the run.
pub(crate) struct Ask {
    pub tsconfig: String,
    pub purpose: Purpose,
    pub timeout: Duration,
    pub output_limit: u64,
}

pub(crate) fn augment(reply: &mut Reply, root: &Path, ask: &Ask) -> Result<(), String> {
    let index = matches!(ask.purpose, Purpose::CodeIndex(_));
    let selected = !matches!(ask.purpose, Purpose::Exports);
    let result = if allowed() {
        run(root, ask, selected.then_some(&reply.facts.files[..]))
            .and_then(|document| admit(reply, root, &document, index))
    } else {
        Err(format!("{NOT_ALLOWED} (set {ALLOW_TYPESCRIPT}=1)"))
    };
    if let Err(reason) = result {
        if index {
            return Err(format!(
                "TypeScript code index requires the compiler: {reason}"
            ));
        }
        note(
            reply,
            &format!("TypeScript declarations are not provided: {reason}"),
        );
    }
    Ok(())
}

/// The first `node` of the `PATH` of this process, as an absolute path.
fn node() -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(if cfg!(windows) { "node.exe" } else { "node" }))
        .find(|path| path.is_file())
}

/// A new directory that only this user can open. The name is never reused and the create call
/// fails if it exists, so no other local user can plant the script that `node` runs (AD-3420).
struct PrivateDir(PathBuf);

impl PrivateDir {
    fn create() -> Result<Self, String> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "archkeel-typescript-{}-{nanos}",
            std::process::id()
        ));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder
            .create(&path)
            .map_err(|error| format!("provider_failed: private directory: {error}"))?;
        Ok(Self(path))
    }
}

impl Drop for PrivateDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(root: &Path, ask: &Ask, files: Option<&[FileFact]>) -> Result<Document, String> {
    let node = node().ok_or("node_not_found: node is not on the PATH")?;
    let dir = PrivateDir::create()?;
    let script = dir.0.join("provider.cjs");
    std::fs::write(&script, SCRIPT)
        .map_err(|error| format!("provider_failed: provider script: {error}"))?;
    let mut command = Command::new(node);
    command.arg(&script);
    if let Some(files) = files {
        let listing = dir.0.join("files.json");
        let paths: Vec<_> = files.iter().map(|file| &file.rel_path).collect();
        let data = serde_json::to_vec(&paths).map_err(|error| error.to_string())?;
        std::fs::write(&listing, data).map_err(|error| error.to_string())?;
        command.arg("--files").arg(listing);
        if let Purpose::CodeIndex(inventory) = &ask.purpose {
            let inputs = dir.0.join("inputs");
            std::fs::write(&inputs, inventory).map_err(|error| error.to_string())?;
            command.arg("--code-index").arg("--inputs").arg(inputs);
        } else {
            command.arg("--verification");
        }
        if let Some(compiler) = std::env::var_os("ARCHKEEL_TYPESCRIPT_COMPILER") {
            if !Path::new(&compiler).is_absolute() {
                return Err("ARCHKEEL_TYPESCRIPT_COMPILER must be absolute".to_owned());
            }
            command.arg("--compiler").arg(compiler);
        }
    }
    let mut child = command
        .arg("--tsconfig")
        .arg(root.join(&ask.tsconfig))
        .arg("--root")
        .arg(root)
        .arg("--diagnostics")
        .env_clear()
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("provider_failed: provider did not start: {error}"))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or("provider_failed: provider has no output")?;
    let limit = ask.output_limit;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = (&mut stdout).take(limit + 1).read_to_end(&mut bytes);
        (read, bytes)
    });
    let deadline = Instant::now() + ask.timeout;
    loop {
        if child
            .try_wait()
            .map_err(|error| format!("provider: {error}"))?
            .is_some()
        {
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("provider_timeout: the TypeScript provider timed out".to_owned());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let (read, bytes) = reader.join().map_err(|_| "provider output thread failed")?;
    read.map_err(|error| format!("provider output: {error}"))?;
    if u64::try_from(bytes.len()).map_or(true, |size| size > limit) {
        return Err(
            "provider_output_limit: the TypeScript provider output is over the limit".to_owned(),
        );
    }
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("provider_failed: provider output is not valid: {error}"))
}

#[path = "typescript_index.rs"]
mod index;
use index::{admit, note};

#[cfg(test)]
#[path = "typescript_declarations_tests.rs"]
mod tests;
