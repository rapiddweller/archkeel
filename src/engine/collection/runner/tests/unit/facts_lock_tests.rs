// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::acquire;
use crate::progress::{step, steps};
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;

#[test]
#[ignore = "child process for the lock test"]
fn lock_owner() {
    let base = std::env::var_os("ARCHKEEL_TEST_LOCK").unwrap();
    let guard = acquire(&std::path::Path::new(&base).join("test.lock")).unwrap();
    std::fs::write(std::path::Path::new(&base).join("held"), b"").unwrap();
    let busy = std::env::var_os("ARCHKEEL_TEST_LOCK_BUSY").is_some();
    for _ in 0..if busy { 15 } else { 8 } {
        if busy {
            step();
        }
        sleep(Duration::from_secs(1));
    }
    drop(guard);
}

fn wait_for_owner(busy: bool) -> (u64, u64) {
    let dir = crate::repository::tests::scratch("facts-lock-progress");
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args(["--exact", "facts_lock::tests::lock_owner", "--ignored"]);
    command.env("ARCHKEEL_TEST_LOCK", dir.as_os_str());
    if busy {
        command.env("ARCHKEEL_TEST_LOCK_BUSY", "1");
    }
    let mut owner = command.spawn().unwrap();
    while !dir.join("held").is_file() {
        assert!(owner.try_wait().unwrap().is_none());
        sleep(Duration::from_millis(50));
    }
    let before = steps();
    let guard = acquire(&dir.join("test.lock")).unwrap();
    let after = steps();
    drop(guard);
    assert!(owner.wait().unwrap().success());
    (before, after)
}

#[test]
#[ignore = "isolated process for the lock test"]
fn busy_waiter() {
    let (before, after) = wait_for_owner(true);
    assert!(after > before);
}

#[test]
#[ignore = "isolated process for the lock test"]
fn stalled_waiter() {
    let (before, after) = wait_for_owner(false);
    assert_eq!(after, before);
}

#[test]
fn waiters_report_only_observed_owner_progress() {
    for test in [
        "facts_lock::tests::busy_waiter",
        "facts_lock::tests::stalled_waiter",
    ] {
        assert!(Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test, "--ignored"])
            .status()
            .unwrap()
            .success());
    }
}

#[test]
#[ignore = "isolated process for the lock test"]
fn acquire_names_publisher_thread_and_releases_on_drop() {
    let dir = crate::repository::tests::scratch("facts-lock-thread");
    let path = dir.join("test.lock");
    let guard = acquire(&path).unwrap();
    assert_eq!(
        guard
            .publisher
            .as_ref()
            .and_then(|handle| handle.thread().name()),
        Some("archkeel-facts-lock")
    );
    assert!(super::try_acquire(&path).unwrap().is_none());
    drop(guard);
    assert!(super::try_acquire(&path).unwrap().is_some());
}

#[test]
#[ignore = "isolated process for the lock test"]
fn acquire_returns_error_and_releases_lock_when_publisher_spawn_fails() {
    let dir = crate::repository::tests::scratch("facts-lock-spawn-fail");
    let path = dir.join("test.lock");
    let error = super::acquire_with(&path, |_, _| Err(std::io::Error::other("spawn failed")))
        .err()
        .expect("spawn failure must propagate");
    assert_eq!(error.kind(), std::io::ErrorKind::Other);
    assert_eq!(error.to_string(), "spawn failed");
    assert!(super::try_acquire(&path).unwrap().is_some());
}

#[test]
fn acquire_lock_lifecycle_and_spawn_failure_cleanup() {
    // Run in isolated child processes so sibling test `Command::spawn` forks cannot hold the FD across `drop`.
    for test in [
        "facts_lock::tests::acquire_names_publisher_thread_and_releases_on_drop",
        "facts_lock::tests::acquire_returns_error_and_releases_lock_when_publisher_spawn_fails",
    ] {
        assert!(Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test, "--ignored"])
            .status()
            .unwrap()
            .success());
    }
}
