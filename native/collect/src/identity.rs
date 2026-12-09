// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The caller-supplied scan identity for one repository run (AD-406).

/// What the caller gives: the scan identity, never facts.
pub struct Identity<'a> {
    /// The canonical absolute repository root.
    pub root: &'a str,
    /// The repository-relative path of the configuration file.
    pub config: &'a str,
    /// Discover the work tree from `root` only when the caller supplied no explicit root.
    pub discover_root: bool,
    /// An optional claim about `HEAD`; the core reads it and refuses a difference.
    pub git_head: Option<&'a str>,
    /// An optional claim about the work tree; the core reads it and refuses a difference.
    pub dirty: Option<bool>,
}

/// Test-only execution counters isolated behind the non-default `test-prep-count` feature (OD-3).
/// Uses `AtomicUsize` counters with a single fixed-size active-thread filter so parallel tests
/// never perturb counter assertions without introducing `thread_local!` or unbounded maps.
#[cfg(feature = "test-prep-count")]
pub(crate) mod prep_count {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Mutex;
    use std::thread::{self, ThreadId};

    use crate::{file_sizes, git, repository, LanguagePrepared, Scanned};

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

    impl LanguagePrepared {
        /// Serialize `test-prep-count` assertions and count only increments from the calling thread.
        pub fn with_prep_counts<T>(run: impl FnOnce() -> T) -> T {
            let _lock = LOCK.lock().unwrap_or_else(|error| error.into_inner());
            let _reset = Reset;
            if let Ok(mut owner) = OWNER.lock() {
                *owner = Some(thread::current().id());
            }
            ACTIVE.store(true, Ordering::Release);
            run()
        }

        /// Number of `repository::survey` calls recorded inside `with_prep_counts`.
        pub fn survey_count() -> usize {
            repository::survey_count()
        }

        /// Number of `git::head` calls recorded inside `with_prep_counts`.
        pub fn git_head_count() -> usize {
            git::head_count()
        }

        /// Number of `git::dirty` calls recorded inside `with_prep_counts`.
        pub fn git_dirty_count() -> usize {
            git::dirty_count()
        }

        /// Number of `repository::root_of` calls recorded inside `with_prep_counts`.
        pub fn root_resolution_count() -> usize {
            repository::root_resolution_count()
        }
    }

    impl Scanned {
        /// Number of `git ls-files` calls executed by file-size measurement inside `with_prep_counts`.
        pub fn file_size_listing_count() -> usize {
            file_sizes::listing_count()
        }

        /// Number of unique file reads executed by file-size measurement inside `with_prep_counts`.
        pub fn file_size_read_count() -> usize {
            file_sizes::read_count()
        }
    }
}
