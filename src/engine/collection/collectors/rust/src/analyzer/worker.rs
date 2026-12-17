// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Run rust-analyzer in its own process (AD-4412). A crash, a panic, the time limit or the memory
//! limit ends only the worker. The collector keeps its scan and names the cause.

use std::io::{Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::ScopedJoinHandle;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::graph::Plan;
use super::query::Answer;

/// The reply of the analyzer for one plan: the message from the worker process.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Worked {
    /// `core`, `alloc` and `std` were loaded.
    pub(super) library: bool,
    pub(super) answers: Vec<Answer>,
}

/// The time budget of the worker. The ArchKeel engine needs about 20 s in a release build.
const TIME_LIMIT: Duration = Duration::from_secs(600);
const POLL: Duration = Duration::from_millis(20);
/// The end of the standard error of a failed worker that the cause quotes.
const STDERR_TAIL: usize = 1024;

/// The answers of the worker that `command` starts, or the cause of its failure.
pub(super) fn run(command: &[String], plan: &Plan) -> Result<Worked, String> {
    run_within(command, plan, TIME_LIMIT)
}

pub(super) fn run_within(
    command: &[String],
    plan: &Plan,
    limit: Duration,
) -> Result<Worked, String> {
    let (program, arguments) = command
        .split_first()
        .ok_or_else(|| "no worker command".to_owned())?;
    let input = serde_json::to_vec(plan).map_err(|why| format!("cannot write the plan: {why}"))?;
    let mut child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|why| format!("cannot start the worker: {why}"))?;
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        stop(&mut child);
        return Err("the worker has no pipes".to_owned());
    };
    std::thread::scope(|scope| {
        // A worker that stops early closes its input: the write error is not the cause.
        scope.spawn(move || stdin.write_all(&input));
        let output = scope.spawn(move || read_all(stdout));
        let errors = scope.spawn(move || read_all(stderr));
        let status = wait(&mut child, limit);
        let output = joined(output)?;
        let errors = joined(errors).unwrap_or_default();
        let status = status?;
        if !status.success() {
            return Err(format!("the worker stopped ({status}){}", tail(&errors)));
        }
        serde_json::from_slice::<Result<Worked, String>>(&output)
            .map_err(|why| format!("cannot read the worker reply: {why}"))?
    })
}

fn wait(child: &mut Child, limit: Duration) -> Result<ExitStatus, String> {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if started.elapsed() >= limit => {
                stop(child);
                return Err(format!("the worker exceeded the time limit of {limit:?}"));
            }
            Ok(None) => std::thread::sleep(POLL),
            Err(why) => {
                stop(child);
                return Err(format!("cannot wait for the worker: {why}"));
            }
        }
    }
}

fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn read_all(mut pipe: impl Read) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    pipe.read_to_end(&mut bytes)
        .map_err(|why| format!("cannot read the worker: {why}"))?;
    Ok(bytes)
}

fn joined(handle: ScopedJoinHandle<'_, Result<Vec<u8>, String>>) -> Result<Vec<u8>, String> {
    handle
        .join()
        .map_err(|_| "the worker reader stopped".to_owned())?
}

/// The last lines of the standard error, as one line.
fn tail(errors: &[u8]) -> String {
    let start = errors.len().saturating_sub(STDERR_TAIL);
    let text = String::from_utf8_lossy(errors.get(start..).unwrap_or_default());
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if lines.is_empty() {
        String::new()
    } else {
        format!(": {}", lines.join(" | "))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/analyzer_worker_tests.rs"]
mod tests;
