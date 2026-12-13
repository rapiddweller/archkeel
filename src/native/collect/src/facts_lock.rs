// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The exclusive compiler-facts cache lock and its progress during contention.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

const INTERVAL: Duration = Duration::from_secs(5);

pub(crate) struct Guard {
    stop: Sender<()>,
    publisher: Option<JoinHandle<()>>,
    _lock: File,
}

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(publisher) = self.publisher.take() {
            let _ = publisher.join();
        }
    }
}

fn open(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
}

pub(crate) fn try_acquire(path: &Path) -> io::Result<Option<File>> {
    let lock = open(path)?;
    match lock.try_lock() {
        Ok(()) => Ok(Some(lock)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

pub(crate) fn acquire(path: &Path) -> io::Result<Guard> {
    acquire_with(
        path,
        #[cfg(test)]
        spawn_publisher,
    )
}

fn spawn_publisher(
    progress: std::path::PathBuf,
    wait: mpsc::Receiver<()>,
) -> io::Result<JoinHandle<()>> {
    std::thread::Builder::new()
        .name("archkeel-facts-lock".into())
        .spawn(move || publish_progress(progress, wait))
}

fn publish_progress(progress: std::path::PathBuf, wait: mpsc::Receiver<()>) {
    let mut seen = crate::progress::steps();
    while wait.recv_timeout(INTERVAL) == Err(RecvTimeoutError::Timeout) {
        let current = crate::progress::steps();
        if current != seen {
            seen = current;
            let _ = std::fs::write(&progress, format!("{} {current}", std::process::id()));
        }
    }
}

fn acquire_with(
    path: &Path,
    #[cfg(test)] spawn_publisher: impl FnOnce(
        std::path::PathBuf,
        mpsc::Receiver<()>,
    ) -> io::Result<JoinHandle<()>>,
) -> io::Result<Guard> {
    let lock = open(path)?;
    let progress = path.with_extension("progress");
    let (stop_waiter, wait) = mpsc::channel::<()>();
    let result = std::thread::scope(|scope| {
        let path = &progress;
        std::thread::Builder::new()
            .name("archkeel-facts-waiter".into())
            .spawn_scoped(scope, move || watch_waiter(path, &wait))?;
        let result = lock.lock();
        drop(stop_waiter);
        result
    });
    result?;
    let (stop, wait) = mpsc::channel::<()>();
    let publisher = spawn_publisher(progress, wait)?;
    Ok(Guard {
        stop,
        publisher: Some(publisher),
        _lock: lock,
    })
}

fn watch_waiter(path: &Path, wait: &mpsc::Receiver<()>) {
    let mut seen = std::fs::read_to_string(path).ok();
    while wait.recv_timeout(INTERVAL) == Err(RecvTimeoutError::Timeout) {
        let Ok(current) = std::fs::read_to_string(path) else {
            continue;
        };
        if !current.is_empty() && seen.as_ref() != Some(&current) {
            seen = Some(current);
            crate::progress::step();
        }
    }
}

#[cfg(test)]
mod tests {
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
}
