// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `archkeel-python-collector`: read one 10.0.0 request on stdin, write one reply (AD-334).
//!
//! The binary is a thin caller of the library (AD-450). The reply is the import survey of the
//! Python collector (phase `imports`), never the whole collection.

#![forbid(unsafe_code)]

use std::io::{Read, Write};
use std::process::ExitCode;

use archkeel_python_collector as collector;
use archkeel_wire::request::decode_python;

/// The stack of the work thread. The parser recurses once for each nested expression, and the
/// token scan bounds that depth before the parse (`stack::MAX_STACK`).
const STACK_BYTES: usize = 256 * 1024 * 1024;

#[cfg(feature = "dump")]
fn dump_flags(arguments: &[String]) -> Option<Result<(), String>> {
    let [_, flag, minor, root] = arguments else {
        return None;
    };
    if flag != "--dump" {
        return None;
    }
    let (minor, root) = (minor.clone(), root.clone());
    Some(on_big_stack(move || collector::dump::run(&minor, &root)))
}

fn run() -> Result<(), String> {
    #[cfg(feature = "dump")]
    if let Some(done) = dump_flags(&std::env::args().collect::<Vec<_>>()) {
        return done;
    }
    let mut payload = Vec::new();
    std::io::stdin()
        .read_to_end(&mut payload)
        .map_err(|error| format!("cannot read the request: {error}"))?;
    let request = decode_python(&payload)?;
    let bytes = on_big_stack(move || collector::compressed_reply(&request, &collector::BUILD))?;
    std::io::stdout()
        .write_all(&bytes)
        .map_err(|error| format!("cannot write the reply: {error}"))
}

/// Run `work` on a thread with a stack of `STACK_BYTES`.
fn on_big_stack<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(work)
        .map_err(|error| format!("cannot start the scan: {error}"))?
        .join()
        .map_err(|_| "the scan stopped without a reply".to_owned())?
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("archkeel-python-collector: {reason}");
            ExitCode::FAILURE
        }
    }
}
