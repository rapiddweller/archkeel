// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Run the compiler provider only with explicit operator consent.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use archkeel_facts::request::TypeScriptRequest;

const SCRIPTS: &[(&str, &str)] = &[
    ("provider.cjs", include_str!("../provider/provider.cjs")),
    ("compiler.cjs", include_str!("../provider/compiler.cjs")),
    ("project.cjs", include_str!("../provider/project.cjs")),
    ("installed.cjs", include_str!("../provider/installed.cjs")),
    ("imports.cjs", include_str!("../provider/imports.cjs")),
    ("runtime.cjs", include_str!("../provider/runtime.cjs")),
    ("pages.cjs", include_str!("../provider/pages.cjs")),
];

/// The first `node` of the `PATH` of this process, as an absolute path.
fn node() -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(if cfg!(windows) { "node.exe" } else { "node" }))
        .find(|path| path.is_file())
}

/// A new directory that only this user can open. The name is never reused and the create call
/// fails if it exists, so no other local user can plant the script that `node` runs (AD-3420).
struct PrivateDir(PathBuf);

impl PrivateDir {
    fn create() -> Result<Self, String> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let serial = NEXT.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "archkeel-typescript-{}-{nanos}-{serial}",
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

pub(crate) fn run(
    request: &TypeScriptRequest,
    scope: &[u8],
    exports: bool,
    inventory: Option<&str>,
    read: impl FnMut(&str) -> Result<Vec<u8>, String>,
) -> Result<Vec<u8>, String> {
    if std::env::var_os("ARCHKEEL_ALLOW_TYPESCRIPT").is_none_or(|value| value != "1") {
        return Err("not_allowed: set ARCHKEEL_ALLOW_TYPESCRIPT=1 to run TypeScript".to_owned());
    }
    let root = Path::new(&request.snapshot.root)
        .canonicalize()
        .map_err(|error| error.to_string())?;
    let node = node().ok_or("node_not_found: node is not on the PATH")?;
    let dir = PrivateDir::create()?;
    for (name, script) in SCRIPTS {
        std::fs::write(dir.0.join(name), script)
            .map_err(|error| format!("provider_failed: {name}: {error}"))?;
    }
    let listing = dir.0.join("scope.json");
    std::fs::write(&listing, scope).map_err(|error| error.to_string())?;
    let mut command = Command::new(node);
    command
        // Bound V8 growth for large projects while keeping the compiler diagnostics.
        .arg("--optimize-for-size")
        .arg(dir.0.join("provider.cjs"))
        .arg("--scope")
        .arg(listing);
    if let Some(inventory) = inventory {
        let inputs = dir.0.join("inputs");
        std::fs::write(&inputs, inventory).map_err(|error| error.to_string())?;
        command.arg("--code-index").arg("--inputs").arg(inputs);
    } else if !exports {
        command.arg("--verification");
    }
    if let Some(compiler) = std::env::var_os("ARCHKEEL_TYPESCRIPT_COMPILER") {
        if !Path::new(&compiler).is_absolute() {
            return Err("ARCHKEEL_TYPESCRIPT_COMPILER must be absolute".to_owned());
        }
        command.arg("--compiler").arg(compiler);
    }
    let mut child = command
        .arg("--tsconfig")
        .arg(root.join(&request.resolver.tsconfig))
        .arg("--root")
        .arg(&root)
        .arg("--diagnostics")
        .env_clear()
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("provider_failed: provider did not start: {error}"))?;
    let stdout = child.stdout.take().ok_or("provider has no output")?;
    let stdin = child.stdin.take().ok_or("provider has no input")?;
    // The scan budget belongs to this thread. Only the child wait can move.
    let (cancel, stop) = mpsc::channel();
    let watcher = std::thread::spawn(move || supervise(child, stop));
    let output = exchange(BufReader::new(stdout), stdin, read);
    if output.is_err() {
        let _ = cancel.send(());
    }
    let status = watcher.join().map_err(|_| "provider wait failed")?;
    let bytes = output?;
    status?;
    Ok(bytes)
}

fn supervise(mut child: Child, stop: Receiver<()>) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return if status.success() {
                Ok(())
            } else {
                Err(format!("provider stopped: {status}"))
            };
        }
        let cancelled = !matches!(
            stop.recv_timeout(Duration::from_millis(10)),
            Err(RecvTimeoutError::Timeout)
        );
        if cancelled || Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("provider_timeout: the TypeScript provider timed out".to_owned());
        }
    }
}

// A JSON string and newline request one file. The final JSON object ends at EOF.
fn exchange(
    mut output: impl BufRead,
    mut input: impl Write,
    mut read: impl FnMut(&str) -> Result<Vec<u8>, String>,
) -> Result<Vec<u8>, String> {
    let mut remaining = 64_u64 << 20;
    let mut line = Vec::new();
    loop {
        line.clear();
        let size = (&mut output)
            .take(remaining + 1)
            .read_until(b'\n', &mut line)
            .map_err(|e| format!("provider output: {e}"))?;
        remaining = remaining
            .checked_sub(size as u64)
            .ok_or("provider_output_limit: excessive TypeScript output")?;
        if !line.ends_with(b"\n") {
            return Ok(line);
        }
        let path: String =
            serde_json::from_slice(&line).map_err(|e| format!("provider path: {e}"))?;
        let data = read(&path)?;
        let len = u32::try_from(data.len()).map_err(|_| "snapshot input too large")?;
        input
            .write_all(&len.to_le_bytes())
            .and_then(|()| input.write_all(&data))
            .map_err(|e| format!("provider input: {e}"))?;
    }
}
