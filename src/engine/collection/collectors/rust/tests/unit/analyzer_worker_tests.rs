// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the analyzer of the collector. Each fake worker is a small shell command.
#![cfg(unix)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::{run, run_within, Answer, Plan, Worked};

fn plan(root: &str) -> Plan {
    let text = format!(
        r#"{{"root":"{root}","library":null,"files":[["a.rs","fn f() {{}}"]],"crates":[]}}"#
    );
    serde_json::from_str(&text).unwrap()
}

fn shell(script: &str) -> Vec<String> {
    vec!["sh".to_owned(), "-c".to_owned(), script.to_owned()]
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archkeel-worker-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_worker_gets_the_plan_and_its_answers_arrive_unchanged() {
    let dir = scratch("roundtrip");
    let worked = Worked {
        library: true,
        answers: vec![Answer {
            site: ("a.rs".to_owned(), 1, 2),
            local: vec![(("b.rs".to_owned(), 3, 4), "f".to_owned())],
            outside: 1,
        }],
    };
    let reply = dir.join("reply.json");
    let received = dir.join("plan.json");
    std::fs::write(
        &reply,
        serde_json::to_vec(&Ok::<_, String>(&worked)).unwrap(),
    )
    .unwrap();
    let script = format!("cat > '{}'; cat '{}'", received.display(), reply.display());
    assert_eq!(run(&shell(&script), &plan("/x")), Ok(worked));
    let sent: Plan = serde_json::from_slice(&std::fs::read(&received).unwrap()).unwrap();
    assert_eq!(sent, plan("/x"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_worker_over_the_time_limit_is_stopped() {
    let started = Instant::now();
    let found = run_within(&shell("sleep 30"), &plan("/x"), Duration::from_millis(200));
    assert_eq!(
        found,
        Err("the worker exceeded the time limit of 200ms".to_owned())
    );
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn each_failure_of_the_worker_names_its_cause() {
    let failed = |command: &[String]| run(command, &plan("/x")).unwrap_err();
    assert_eq!(failed(&[]), "no worker command");
    assert!(failed(&["/nonexistent/archkeel-worker".to_owned()])
        .starts_with("cannot start the worker: "));
    assert!(
        failed(&shell("cat >/dev/null; echo nope")).starts_with("cannot read the worker reply: ")
    );
    // A panic in a release build aborts: the worker ends by a signal.
    assert!(failed(&shell("cat >/dev/null; kill -ABRT $$"))
        .starts_with("the worker stopped (signal: 6"));
    assert_eq!(
        failed(&shell(r#"cat >/dev/null; echo '{"Err":"no plan"}'"#)),
        "no plan"
    );
}

/// A descendant that keeps the pipes open cannot hold the scan past the time limit.
#[test]
fn a_descendant_of_the_worker_cannot_hold_the_scan() {
    let started = Instant::now();
    let timed_out = run_within(
        &shell("sleep 30 & sleep 30"),
        &plan("/x"),
        Duration::from_millis(200),
    );
    assert_eq!(
        timed_out,
        Err("the worker exceeded the time limit of 200ms".to_owned())
    );
    let ended = run_within(
        &shell("cat >/dev/null; sleep 30 &"),
        &plan("/x"),
        Duration::from_millis(200),
    );
    assert_eq!(
        ended,
        Err("a process of the worker kept its output open past the time limit".to_owned())
    );
    assert!(started.elapsed() < Duration::from_secs(10));
}
