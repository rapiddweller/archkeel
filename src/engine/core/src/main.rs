// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! archkeel-core, slice 0b of WP6 (AD-359, AD-363, epic #880).
//!
//! The core process answers a rule catalog request without a scan. For a scan request
//! (`archkeel-core scan`, AD-406): the core runs the linked collector in its own process through
//! `archkeel-runner` and takes no reply bytes. The kinds `dual-run` (AD-360) and `check` (AD-390)
//! carry a collector reply and trust it, so they exist in test builds and with the feature
//! `harness` only (#1095). The core decides the rule kinds of the contract and writes their
//! `violations` rows; each part that no slice has ported answers with its name.
//!
//! The frame has the status of the run (PASS, FAIL or UNKNOWN) and an explaining row for each
//! rule that is not PASS (AD-361, AD-378). Both come only from the ruling of the report (AD-388). The status is in the frame,
//! not in the exit code. Exit codes: 0 for a frame without a gap, 3 for a frame that names an
//! unsupported or refused part, 2 for a request that the core cannot read or a frame whose
//! status has no explaining row (no frame is written), 1 for an I/O error.

mod capability;
mod connectors;
mod contract;
mod contract_edit;
mod contract_operation;
mod contract_result;
mod decode;
mod dual_run;
mod engine;
mod gap_rows;
mod github_window_reviews;
mod hygiene;
mod ingest;
mod part;
mod phase_timings;
mod provenance;
mod refusal;
mod report;
mod request;
mod rule_catalog;
mod rules;
mod scan;
mod scan_contracts;
mod section_rows;
mod store_identity;
mod store_publish;
mod store_publish_code;
mod store_publish_context;
/// The exit code of a frame that names an unsupported or refused part.
const NAMES_A_GAP: u8 = 3;
/// The bytes of a scan request: the root, the config and a few flags. The core reads the files.
const SCAN_REQUEST_LIMIT: u64 = 1 << 20;
/// The bytes of a request that carries a collector reply as hex text (the harness and the check
/// request): twice the largest reply that Admission accepts.
#[cfg(any(test, feature = "harness"))]
const REPLY_REQUEST_LIMIT: u64 = 1 << 30;

use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;

use archkeel_runner::PhaseClock;

// The request kinds that carry a reply (#1095): test builds and the feature `harness` only.
#[cfg(any(test, feature = "harness"))]
mod check;

/// The allocator of the core. It has no limit, except in the rust-analyzer worker (AD-4412).
#[global_allocator]
static ALLOCATOR: cap::Cap<std::alloc::System> = cap::Cap::new(std::alloc::System, usize::MAX);

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments == [archkeel_runner::rust_navigation::RUST_NAVIGATION_WORKER] {
        let limit = |bytes| {
            ALLOCATOR
                .set_limit(bytes)
                .map_err(|()| format!("cannot set the memory limit of {bytes} bytes"))
        };
        return match archkeel_runner::rust_navigation::rust_navigation_worker(limit) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("archkeel-core: {error}");
                ExitCode::FAILURE
            }
        };
    }
    if arguments == ["prepare-rustc-facts"] {
        return match archkeel_runner::prepare_rustc_facts() {
            Ok(digest) => {
                println!("{digest}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("archkeel-core: {error}");
                ExitCode::FAILURE
            }
        };
    }
    let catalog = match arguments.as_slice() {
        [kind, native] if kind == "--check-build-tree" => {
            return check_build_tree(Path::new(native))
        }
        [kind] if kind == "rules" => Some(false),
        [kind, form] if kind == "rules" && form == "--text" => Some(true),
        _ => None,
    };
    if let Some(text) = catalog {
        return match rule_catalog::write(text, io::stdout().lock()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("archkeel-core: {error}");
                ExitCode::FAILURE
            }
        };
    }
    // For a scan, the core calls the linked collector (AD-406).
    // The `dual-run` and `check` kinds carry a collector
    // reply and trust it, so they exist in test builds and with the feature `harness` only
    // (#1095): no caller of a release binary can make a producer trusted.
    if let Some(cache_override) = store_publish::parse_store_args(&arguments) {
        return respond_store(cache_override.as_deref());
    }
    match arguments.as_slice() {
        #[cfg(any(test, feature = "harness"))]
        [kind] if kind == "dual-run" => respond_with(RequestKind::DualRun, REPLY_REQUEST_LIMIT),
        #[cfg(any(test, feature = "harness"))]
        [kind] if kind == "check" => respond_with(RequestKind::Check, REPLY_REQUEST_LIMIT),
        [kind] if kind == "scan" => respond_with(RequestKind::Scan, SCAN_REQUEST_LIMIT),
        [kind] if kind == "check-identity" => respond_identity(SCAN_REQUEST_LIMIT),
        _ => {
            eprintln!(
                "usage: archkeel-core scan [--store [<cache_root>]] | check-identity (JSON on stdin) | rules [--text] | prepare-rustc-facts"
            );
            ExitCode::from(2)
        }
    }
}

fn respond_store(cache_override: Option<&Path>) -> ExitCode {
    let input = match read_request(io::stdin().lock(), SCAN_REQUEST_LIMIT) {
        Ok(input) => input,
        Err(Unread::Over) => {
            eprintln!("archkeel-core: the request is larger than {SCAN_REQUEST_LIMIT} bytes");
            return ExitCode::from(2);
        }
        Err(Unread::Io(error)) => {
            eprintln!("archkeel-core: {error}");
            return ExitCode::FAILURE;
        }
    };
    let clock = PhaseClock::monotonic();
    let beating = heartbeat::start();
    let receipt = store_publish::publish_base_from_request(&input, cache_override, &clock);
    beating.stop();
    match receipt {
        Ok(value) => {
            let mut out = io::stdout().lock();
            match serde_json::to_writer(&mut out, &value) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("{error}");
                    ExitCode::FAILURE
                }
            }
        }
        Err((code, message)) => {
            eprintln!("{message}");
            ExitCode::from(code)
        }
    }
}

enum RequestKind {
    #[cfg(any(test, feature = "harness"))]
    DualRun,
    #[cfg(any(test, feature = "harness"))]
    Check,
    Scan,
}

fn respond_with(kind: RequestKind, limit: u64) -> ExitCode {
    let input = match read_request(io::stdin().lock(), limit) {
        Ok(input) => input,
        Err(Unread::Over) => {
            eprintln!("archkeel-core: the request is larger than {limit} bytes");
            return ExitCode::from(2);
        }
        Err(Unread::Io(error)) => {
            eprintln!("archkeel-core: {error}");
            return ExitCode::FAILURE;
        }
    };
    let beating = heartbeat::start();
    let mut out = io::stdout().lock();
    let (code, message) = match kind {
        #[cfg(any(test, feature = "harness"))]
        RequestKind::DualRun => {
            write_response(dual_run::answer(&input).map_err(Into::into), &mut out)
        }
        #[cfg(any(test, feature = "harness"))]
        RequestKind::Check => write_response(check::answer(&input).map_err(Into::into), &mut out),
        RequestKind::Scan => write_scan(&input, &mut out),
    };
    beating.stop();
    if let Some(message) = message {
        eprintln!("{message}");
    }
    ExitCode::from(code)
}

fn respond_identity(limit: u64) -> ExitCode {
    let input = match read_request(io::stdin().lock(), limit) {
        Ok(input) => input,
        Err(Unread::Over) => {
            eprintln!("archkeel-core: the request is larger than {limit} bytes");
            return ExitCode::from(2);
        }
        Err(Unread::Io(error)) => {
            eprintln!("archkeel-core: {error}");
            return ExitCode::FAILURE;
        }
    };
    let response = match store_identity::answer(&input) {
        Ok(response) => response,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    let mut out = io::stdout().lock();
    match serde_json::to_writer(&mut out, &response) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn check_build_tree(native: &Path) -> ExitCode {
    let checked = archkeel_build_support::check_tree(native, env!("ARCHKEEL_CODE_DIGEST"));
    match checked {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("archkeel-core: {error}; run `make core` for this checkout");
            ExitCode::FAILURE
        }
    }
}

fn write_scan(input: &[u8], out: &mut impl Write) -> (u8, Option<refusal::Error>) {
    let clock = PhaseClock::monotonic();
    match scan::operation(input, &clock) {
        Ok(scan::ScanResult::Measured(answer)) => {
            write_response(Ok::<_, refusal::Error>(*answer), out)
        }
        Ok(scan::ScanResult::Contract(result)) => match serde_json::to_writer(out, &result) {
            Ok(()) => (0, None),
            Err(error) => (1, Some(error.to_string().into())),
        },
        Ok(scan::ScanResult::Edit(result)) => match serde_json::to_writer(out, &result) {
            Ok(()) => (0, None),
            Err(error) => (1, Some(error.to_string().into())),
        },
        Err(error) => (2, Some(error)),
    }
}

#[cfg(test)]
fn scan_answer(input: &[u8]) -> Result<dual_run::Answered, refusal::Error> {
    let clock = PhaseClock::monotonic();
    match scan::operation(input, &clock)? {
        scan::ScanResult::Measured(answer) => Ok(*answer),
        scan::ScanResult::Contract(_) | scan::ScanResult::Edit(_) => {
            Err("expected a measurement result".to_owned().into())
        }
    }
}

/// Why a request was not read.
enum Unread {
    /// More than the limit: the rest of stdin is never read.
    Over,
    Io(io::Error),
}

/// Read the request, at most `limit` bytes. The read stops one byte after the limit, so the memory
/// of a refused request is bounded by the limit and not by the size of stdin.
fn read_request(input: impl Read, limit: u64) -> Result<Vec<u8>, Unread> {
    let mut bytes = Vec::new();
    input
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(Unread::Io)?;
    if bytes.len() as u64 > limit {
        return Err(Unread::Over);
    }
    Ok(bytes)
}

/// The proof of progress on standard error while a request runs (AD-2380): the shell stops the core
/// after a silence, not after a fixed total time. The core writes the line only when the run made
/// progress since the last line: a collector or a phase started or ended, or the compiler-facts
/// build wrote output. A hung collector gives no line. A frame never shares this line.
mod heartbeat {
    use std::io;
    use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
    use std::thread::JoinHandle;
    use std::time::Duration;

    pub(super) const LINE: &str = "archkeel-core-heartbeat";
    const EVERY: Duration = Duration::from_secs(10);

    pub(super) struct Beating(Sender<()>, Option<JoinHandle<()>>);

    pub(super) fn start() -> Beating {
        let (stop, wait) = channel();
        let thread = std::thread::Builder::new()
            .name("archkeel-heartbeat".into())
            .spawn(move || beat(&wait));
        Beating::from_spawn(stop, thread)
    }

    #[cfg(test)]
    pub(super) fn thread_name(beating: &Beating) -> Option<&str> {
        beating.1.as_ref().and_then(|handle| handle.thread().name())
    }

    fn beat(wait: &Receiver<()>) {
        // The first line says that the request reached the core and began.
        eprintln!("{LINE}");
        let mut seen = archkeel_runner::steps();
        while wait.recv_timeout(EVERY) == Err(RecvTimeoutError::Timeout) {
            let now = archkeel_runner::steps();
            if now != seen {
                seen = now;
                eprintln!("{LINE}");
            }
        }
    }

    impl Beating {
        // A missing progress thread must not prevent the core from answering.
        pub(super) fn from_spawn(stop: Sender<()>, thread: io::Result<JoinHandle<()>>) -> Self {
            Self(stop, thread.ok())
        }

        pub(super) fn stop(self) {
            drop(self.0);
            if let Some(thread) = self.1 {
                let _ = thread.join();
            }
        }
    }
}

/// Answer one dual-run request (the tests of the frame bytes call this).
#[cfg(test)]
fn respond(input: &[u8], out: &mut impl Write) -> (u8, Option<String>) {
    write_response(dual_run::answer(input), out)
}

/// Answer one request: the frame is written one time to `out`, or no frame and a message. The
/// first value is the exit code.
fn write_response<E: From<String>>(
    answered: Result<dual_run::Answered, E>,
    out: &mut impl Write,
) -> (u8, Option<E>) {
    let answered = match answered {
        Ok(answered) => answered,
        Err(message) => return (2, Some(message)),
    };
    let encoding = answered.timings_asked.then(std::time::Instant::now);
    let bytes = match serde_json::to_vec(&Response {
        frame: &answered.frame,
    }) {
        Ok(bytes) => bytes,
        Err(error) => return (2, Some(error.to_string().into())),
    };
    let encoded = encoding.map(|started| started.elapsed());
    if let Err(error) = out.write_all(&bytes) {
        return (1, Some(error.to_string().into()));
    }
    // The seconds of the phases go to standard error (#659).
    if let Some(encoded) = encoded {
        let line = answered
            .timings
            .map_or_else(dual_run::Phases::refused_line, |mut phases| {
                phases.render += encoded;
                phases.wall += encoded;
                phases.line()
            });
        eprintln!("{line}");
    }
    (if answered.names_a_gap { NAMES_A_GAP } else { 0 }, None)
}

#[derive(::serde::Serialize)]
struct Response<'a> {
    frame: &'a dual_run::Frame,
}

#[cfg(test)]
#[path = "../tests/unit/frame_schema.rs"]
mod frame_schema;
#[cfg(test)]
#[path = "../tests/unit/main_tests.rs"]
mod tests;
