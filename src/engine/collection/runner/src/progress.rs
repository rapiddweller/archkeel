// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The count of progress points of a run (AD-2380). A progress point is the start or the end of a
//! collector or of a phase, or output of the compiler-facts build. The core reads the count to
//! tell the shell that the run moves.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::Duration;

static STEPS: AtomicU64 = AtomicU64::new(0);

/// Record one progress point.
pub(crate) fn step() {
    STEPS.fetch_add(1, Ordering::Relaxed);
}

/// The number of progress points so far.
pub fn steps() -> u64 {
    STEPS.load(Ordering::Relaxed)
}

/// Run a compiler command and count its output and log growth as progress.
pub(crate) fn output(command: &mut Command, log: Option<&Path>) -> std::io::Result<Output> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let Some(mut stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(std::io::Error::other("missing stdout"));
    };
    let (stop, wait) = mpsc::channel::<()>();
    let result = std::thread::scope(|scope| {
        if let Some(log) = log {
            scope.spawn(move || watch(log, &wait));
        }
        let mut bytes = Vec::new();
        let read = read_output(&mut stdout, &mut bytes);
        if read.is_err() {
            let _ = child.kill();
        }
        let output = child.wait_with_output();
        drop(stop);
        read?;
        let mut output = output?;
        output.stdout = bytes;
        Ok(output)
    });
    step();
    result
}

fn read_output(stdout: &mut impl Read, bytes: &mut Vec<u8>) -> std::io::Result<()> {
    let mut buffer = [0; 8192];
    loop {
        let count = match stdout.read(&mut buffer) {
            Ok(count) => count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        if count == 0 {
            return Ok(());
        }
        let Some(chunk) = buffer.get(..count) else {
            return Err(std::io::Error::other("invalid stdout length"));
        };
        bytes.extend_from_slice(chunk);
        for _ in 0..chunk.iter().filter(|byte| **byte == b'\n').count().max(1) {
            step();
        }
    }
}

fn watch(log: &Path, wait: &mpsc::Receiver<()>) {
    let mut size = 0;
    while wait.recv_timeout(Duration::from_secs(1)) == Err(mpsc::RecvTimeoutError::Timeout) {
        let current = std::fs::metadata(log).map_or(0, |meta| meta.len());
        if current > size {
            step();
        }
        size = current;
    }
}

#[cfg(all(test, unix))]
#[path = "../tests/unit/progress_tests.rs"]
mod tests;
