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
#[path = "../tests/unit/facts_lock_tests.rs"]
mod tests;
