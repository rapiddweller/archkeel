// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Run the rust-analyzer navigation worker (AD-4412).

use std::io::{Read, Write};

/// The argument that starts the core as the rust-analyzer worker.
pub(crate) const RUST_NAVIGATION_WORKER: &str = "rust-navigation";

/// This executable with the worker argument. Without its path the command is empty, and the
/// collector names the failure.
pub(crate) fn worker_command() -> Vec<String> {
    std::env::current_exe()
        .map(|path| {
            vec![
                path.to_string_lossy().into_owned(),
                RUST_NAVIGATION_WORKER.to_owned(),
            ]
        })
        .unwrap_or_default()
}

/// Serve one worker request: set the memory limit with `limit_memory`, read the plan from the
/// standard input and write the answers to the standard output.
pub(crate) fn rust_navigation_worker(
    limit_memory: impl FnOnce(usize) -> std::io::Result<()>,
) -> std::io::Result<()> {
    limit_memory(archkeel_rust_collector::NAVIGATION_MEMORY_BYTES)?;
    let mut plan = Vec::new();
    std::io::stdin()
        .lock()
        .read_to_end(&mut plan)
        .map_err(|why| std::io::Error::new(why.kind(), format!("cannot read the plan: {why}")))?;
    let answers = archkeel_rust_collector::navigation_worker(&plan);
    std::io::stdout()
        .lock()
        .write_all(&answers)
        .map_err(|why| std::io::Error::new(why.kind(), format!("cannot write the answers: {why}")))
}
