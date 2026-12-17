// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Select rust-analyzer navigation for a Rust code index, find its standard library sources and
//! serve the worker process that runs the analyzer (AD-4412).

use std::io::{Read, Write};
use std::path::Path;

use archkeel_facts::request::{Resolver, RustAnalyzer};

use crate::rustc_facts::{channel, output_of, FactsTools};
use crate::LanguagePrepared;

/// The argument that starts the core as the rust-analyzer worker.
pub const RUST_NAVIGATION_WORKER: &str = "rust-navigation";

impl LanguagePrepared {
    /// Select the analyzer for a Rust code index. Another language or a verification scan keeps
    /// its request: navigation evidence never enters a binding decision (AD-4412).
    pub fn navigate_rust(&mut self) {
        if let Resolver::Rust(settings) = &mut self.request.request.resolver {
            if settings.code_index {
                settings.analyzer = Some(RustAnalyzer {
                    library: library(&FactsTools::system()),
                    worker: Some(worker_command()),
                });
            }
        }
    }
}

/// This executable with the worker argument. Without its path the command is empty, and the
/// collector names the failure.
fn worker_command() -> Vec<String> {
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
pub fn rust_navigation_worker(
    limit_memory: impl FnOnce(usize) -> Result<(), String>,
) -> Result<(), String> {
    limit_memory(archkeel_rust_collector::NAVIGATION_MEMORY_BYTES)?;
    let mut plan = Vec::new();
    std::io::stdin()
        .lock()
        .read_to_end(&mut plan)
        .map_err(|why| format!("cannot read the plan: {why}"))?;
    let answers = archkeel_rust_collector::navigation_worker(&plan);
    std::io::stdout()
        .lock()
        .write_all(&answers)
        .map_err(|why| format!("cannot write the answers: {why}"))
}

/// The `library` directory of `rust-src` of the pinned toolchain. `None` leaves a named gap.
fn library(tools: &FactsTools) -> Option<String> {
    let sysroot = output_of(tools, &["run", channel()?, "rustc", "--print", "sysroot"]).ok()??;
    let path = Path::new(sysroot.trim()).join("lib/rustlib/src/rust/library");
    path.join("std/src/lib.rs")
        .is_file()
        .then(|| path.to_string_lossy().into_owned())
}
