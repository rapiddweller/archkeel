// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Test-only atomic preparation counters behind the non-default `test-prep-count` feature (OD-3).
//!
//! Uses `AtomicUsize` counters with a single fixed-size active-thread filter so parallel tests
//! never perturb counter assertions without introducing `thread_local!` or unbounded maps.

mod access;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread::{self, ThreadId};

static LOCK: Mutex<()> = Mutex::new(());
static ACTIVE: AtomicBool = AtomicBool::new(false);
static OWNER: Mutex<Option<ThreadId>> = Mutex::new(None);

struct Reset;

impl Drop for Reset {
    fn drop(&mut self) {
        ACTIVE.store(false, Ordering::Release);
        if let Ok(mut owner) = OWNER.lock() {
            *owner = None;
        }
    }
}

pub(crate) fn bump(counter: &AtomicUsize) {
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let current = thread::current().id();
    if OWNER
        .lock()
        .ok()
        .is_some_and(|owner| *owner == Some(current))
    {
        counter.fetch_add(1, Ordering::Relaxed);
    }
}

pub(crate) fn get(counter: &AtomicUsize) -> usize {
    counter.load(Ordering::Relaxed)
}

fn with_prep_counts<T>(run: impl FnOnce() -> T) -> T {
    let _lock = LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let _reset = Reset;
    if let Ok(mut owner) = OWNER.lock() {
        *owner = Some(thread::current().id());
    }
    ACTIVE.store(true, Ordering::Release);
    run()
}
