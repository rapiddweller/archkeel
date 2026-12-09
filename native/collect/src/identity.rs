// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The caller-supplied scan identity for one repository run (AD-406).

use std::sync::Mutex;
use std::thread::{self, ThreadId};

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

/// Thread-isolated execution counter without `thread_local!` macro expansion.
pub(crate) struct ThreadCounter(Mutex<Vec<(ThreadId, usize)>>);

impl ThreadCounter {
    pub(crate) const fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }

    pub(crate) fn bump(&self) {
        let id = thread::current().id();
        if let Ok(mut rows) = self.0.lock() {
            if let Some((_, count)) = rows.iter_mut().find(|(owner, _)| *owner == id) {
                *count += 1;
            } else {
                rows.push((id, 1));
            }
        }
    }

    pub(crate) fn get(&self) -> usize {
        let id = thread::current().id();
        self.0
            .lock()
            .ok()
            .and_then(|rows| rows.iter().find(|(owner, _)| *owner == id).map(|(_, n)| *n))
            .unwrap_or(0)
    }
}
