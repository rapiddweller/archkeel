// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The binary of the native Dart collector (#880): a thin caller of the library.
//!
//! It decodes the Dart request (`archkeel_dart_collector::decode`) and still writes no reply: a
//! valid request gives exit code 2. The wheel does not carry the binary and the host has no
//! launcher for it, so a native Dart reply can never give PASS.

use std::io::{Read, Write};
use std::process::ExitCode;

const NO_REPLY: &str = "archkeel-dart-collector: the request is valid, but the native Dart \
    collector writes no reply before the wiring of #880";

fn main() -> ExitCode {
    let (code, message) = match request() {
        Ok(()) => (ExitCode::from(2), NO_REPLY.to_owned()),
        Err(error) => (
            ExitCode::from(1),
            format!("archkeel-dart-collector: {error}"),
        ),
    };
    if !message.is_empty() {
        let _ = writeln!(std::io::stderr(), "{message}");
    }
    code
}

/// Read and decode the request on stdin (3.0.0, 8.0.0 or 9.0.0 with the Dart resolver).
fn request() -> Result<(), String> {
    let mut payload = Vec::new();
    std::io::stdin()
        .read_to_end(&mut payload)
        .map_err(|error| format!("cannot read the request: {error}"))?;
    archkeel_dart_collector::decode(&payload).map(|_| ())
}
