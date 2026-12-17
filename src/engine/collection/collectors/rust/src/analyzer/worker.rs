// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Run rust-analyzer in its own process (AD-4412). A crash, a panic, the time limit or the memory
//! limit ends only the worker. The collector keeps its scan and names the cause.

use std::io::{Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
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
/// How long the collector still reads a worker that ended at its time limit.
const GRACE: Duration = Duration::from_secs(1);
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
    let deadline = Instant::now() + limit;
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
    // The pipe threads are detached: a descendant of the worker can keep a pipe open after the
    // worker ends, and the time limit must still hold. A write error is never the cause.
    std::thread::spawn(move || stdin.write_all(&input));
    let output = drain(stdout);
    let errors = drain(stderr);
    let status = wait(&mut child, deadline, limit)?;
    if !status.success() {
        let errors = received(&errors, GRACE).unwrap_or_default();
        return Err(format!("the worker stopped ({status}){}", tail(&errors)));
    }
    let output = received(
        &output,
        deadline
            .saturating_duration_since(Instant::now())
            .max(GRACE),
    )?;
    serde_json::from_slice::<Result<Worked, String>>(&output)
        .map_err(|why| format!("cannot read the worker reply: {why}"))?
}

fn wait(child: &mut Child, deadline: Instant, limit: Duration) -> Result<ExitStatus, String> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if Instant::now() >= deadline => {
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

/// Read a pipe to its end on a detached thread.
fn drain(mut pipe: impl Read + Send + 'static) -> Receiver<Result<Vec<u8>, String>> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = pipe
            .read_to_end(&mut bytes)
            .map(|_| bytes)
            .map_err(|why| format!("cannot read the worker: {why}"));
        let _ = sender.send(read);
    });
    receiver
}

fn received(
    receiver: &Receiver<Result<Vec<u8>, String>>,
    within: Duration,
) -> Result<Vec<u8>, String> {
    match receiver.recv_timeout(within) {
        Ok(read) => read,
        Err(RecvTimeoutError::Timeout) => {
            Err("a process of the worker kept its output open past the time limit".to_owned())
        }
        Err(RecvTimeoutError::Disconnected) => Err("the worker reader stopped".to_owned()),
    }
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
