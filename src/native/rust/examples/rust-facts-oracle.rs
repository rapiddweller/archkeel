// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Feed raw Rust facts to the external test oracles (AD-335).

#![forbid(unsafe_code)]

use std::io::{Read, Write};
use std::process::ExitCode;

use archkeel_facts::protocol::reply_version;
use archkeel_rust_collector::{encoded_reply, provenance};
use archkeel_wire::request::decode_rust;

/// The stack of the scan thread. The system gives address space, not memory, until it is used.
const STACK_BYTES: usize = 256 * 1024 * 1024;

fn run() -> Result<Vec<u8>, String> {
    let mut payload = Vec::new();
    std::io::stdin()
        .read_to_end(&mut payload)
        .map_err(|error| format!("cannot read the request: {error}"))?;
    let request = decode_rust(&payload)?;
    // The walk over a tree of `syn` uses one frame for each level. A big stack and the limit of
    // `nesting.rs` together mean that no file ends the whole scan.
    let worker = std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(move || {
            encoded_reply(
                &request,
                provenance(),
                reply_version(request.protocol_version),
            )
        })
        .map_err(|error| format!("cannot start the scan: {error}"))?;
    worker
        .join()
        .map_err(|_| "the scan stopped without a reply".to_owned())?
}

fn main() -> ExitCode {
    finish(run())
}

fn finish(result: Result<Vec<u8>, String>) -> ExitCode {
    match result.and_then(|reply| {
        std::io::stdout()
            .write_all(&reply)
            .map_err(|error| format!("cannot write the reply: {error}"))
    }) {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("Rust oracle input: {reason}");
            ExitCode::FAILURE
        }
    }
}
