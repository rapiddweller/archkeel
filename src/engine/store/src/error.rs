// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Error values returned by persistent SQLite store operations.

use std::{fmt, io};

/// Failure returned by [`crate::probe_store`], [`crate::write_base_store`], or [`crate::write_code_store`].
#[derive(Debug)]
pub enum StoreError {
    /// Filesystem I/O failure.
    Io(io::Error),
    /// SQLite driver or query failure.
    Sqlite(rusqlite::Error),
    /// Cache or generation size budget exhausted.
    BudgetExhausted(String),
    /// Caller precheck rejected the build before publication.
    PrecheckFailed(String),
    /// Invalid store plan, path, or input field.
    InvalidInput(String),
    /// Lock remained busy past its timeout.
    Busy(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "store I/O error: {err}"),
            Self::Sqlite(err) => write!(f, "store SQLite error: {err}"),
            Self::BudgetExhausted(msg) => write!(f, "store cache budget exhausted: {msg}"),
            Self::PrecheckFailed(msg) => write!(f, "store precheck failed: {msg}"),
            Self::InvalidInput(msg) => write!(f, "invalid store input: {msg}"),
            Self::Busy(msg) => write!(f, "store lock busy: {msg}"),
        }
    }
}

impl std::error::Error for StoreError {}
impl From<io::Error> for StoreError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}
impl From<rusqlite::Error> for StoreError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Sqlite(err)
    }
}
