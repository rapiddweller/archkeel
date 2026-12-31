// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Error values returned by persistent SQLite store operations.

use std::{fmt, io};

use crate::schema::LayerKind;

/// Failure returned by persistent Store operations.
#[derive(Debug)]
pub enum StoreError {
    /// Filesystem I/O failure.
    Io(io::Error),
    /// SQLite driver or query failure.
    Sqlite(rusqlite::Error),
    /// Cache or generation size budget exhausted.
    BudgetExhausted(String),
    /// Store build hit `SQLITE_FULL` under `max_page_count`: `(layer, limit_bytes, confirmed)`.
    SizeLimitExceeded(LayerKind, u64, bool),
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
            Self::SizeLimitExceeded(layer, limit_bytes, confirmed) => {
                let (u, s) = [(1 << 30, "GiB"), (1 << 20, "MiB"), (1 << 10, "KiB")]
                    .into_iter()
                    .find(|(u, _)| *limit_bytes >= *u && limit_bytes.is_multiple_of(*u))
                    .unwrap_or((1, "bytes"));
                let kind = [", or the disk is full", ""][usize::from(*confirmed)];
                write!(
                    f,
                    "the {} store reached its configured size limit of {} {s}{kind}",
                    layer.as_str(),
                    limit_bytes / u
                )
            }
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
