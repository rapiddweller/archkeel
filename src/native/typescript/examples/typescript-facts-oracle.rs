// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Feed raw TypeScript facts to the external test oracles (AD-340).

#![forbid(unsafe_code)]

use std::io::Read;
use std::process::ExitCode;

use archkeel_facts::protocol::reply_version;
use archkeel_typescript_collector::{provenance, reply};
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
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("TypeScript oracle input: {reason}");
            ExitCode::FAILURE
        }
    }
}
