// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `archkeel-typescript-collector`: read one collection request on stdin, write one reply.
//!
//! The host spawns this binary like any collector from `[scan].collector_argv`. It bounds time
//! and output, and it validates the reply. A failure exits nonzero with its reason on stderr.
//! The collection is the library of this package (`lib.rs`, AD-406); this file is its thin
//! process wrapper.

#![forbid(unsafe_code)]

use std::io::Read;
use std::process::ExitCode;

use archkeel_typescript_collector::{provenance, reply, typed_reply, TEST_FEATURES};
use archkeel_wire::protocol::reply_version;
use archkeel_wire::request::decode;

fn run() -> Result<(), String> {
    let mut payload = Vec::new();
    std::io::stdin()
        .read_to_end(&mut payload)
        .map_err(|error| format!("cannot read the request: {error}"))?;
    let request = decode(&payload)?;
    // The compressed reply goes to stdout as it is made. A failure after the first byte leaves a
    // partial reply and a nonzero exit, which the host refuses.
    let stdout = std::io::stdout();
    reply(
        &request,
        provenance(),
        reply_version(request.protocol_version),
        stdout.lock(),
    )
}

fn main() -> ExitCode {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--build-tree")) {
        println!("{}", env!("ARCHKEEL_CODE_DIGEST"));
        return ExitCode::SUCCESS;
    }
    if let Some(exit) =
        archkeel_wire::worker::serve_v1(decode, TEST_FEATURES, |request, version| {
            archkeel_snapshot::work::bounded(|| typed_reply(request, provenance(), version))
        })
    {
        return exit;
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("archkeel-typescript-collector: {reason}");
            ExitCode::FAILURE
        }
    }
}
