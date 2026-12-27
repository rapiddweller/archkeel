// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Start and serve the worker process of an embedded language analyzer (AD-4412).

use std::io::{self, Read, Write};

/// The argument that starts the core as the rust-analyzer worker.
pub(crate) const RUST_NAVIGATION_WORKER: &str = "rust-navigation";
/// The argument that starts the core as the java-analyzer worker.
pub(crate) const JAVA_NAVIGATION_WORKER: &str = "java-navigation";

/// The memory budget of a worker process. rust-analyzer needs about 1.1 GB for the ArchKeel engine.
const MEMORY_BYTES: usize = 4 << 30;

/// This executable with the worker argument. Without its path the command is empty, and the
/// collector names the failure.
pub(crate) fn command(worker: &str) -> Vec<String> {
    std::env::current_exe()
        .map(|path| vec![path.to_string_lossy().into_owned(), worker.to_owned()])
        .unwrap_or_default()
}

/// Handle one collection subprocess. Leave other command lines to Core.
pub fn run_collection_command(
    args: &[String],
    limit_memory: impl FnOnce(usize) -> io::Result<()>,
) -> Option<io::Result<()>> {
    let [command] = args else { return None };
    let plan = || limit_memory(MEMORY_BYTES).and_then(|()| read_plan());
    match command.as_str() {
        RUST_NAVIGATION_WORKER => {
            Some(plan().and_then(|plan| reply(&archkeel_rust_collector::navigation_worker(&plan))))
        }
        JAVA_NAVIGATION_WORKER => {
            Some(plan().and_then(|plan| reply(&archkeel_java_collector::navigation_worker(&plan))))
        }
        "prepare-rustc-facts" => Some(
            crate::rustc_facts_preparation::prepare_rustc_facts()
                .map_err(|why| io::Error::other(why.to_string()))
                .and_then(|digest| writeln!(io::stdout().lock(), "{digest}")),
        ),
        _ => None,
    }
}

fn read_plan() -> io::Result<Vec<u8>> {
    let mut plan = Vec::new();
    io::stdin()
        .lock()
        .read_to_end(&mut plan)
        .map(|_| plan)
        .map_err(|why| io::Error::new(why.kind(), format!("cannot read the plan: {why}")))
}

fn reply(answers: &[u8]) -> io::Result<()> {
    io::stdout()
        .lock()
        .write_all(answers)
        .map_err(|why| io::Error::new(why.kind(), format!("cannot write the answers: {why}")))
}
