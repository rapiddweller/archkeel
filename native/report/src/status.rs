// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The engine frame status rule and its unexplained outcomes.

use std::fmt;

/// A status without the row that explains it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unexplained {
    /// FAIL without a violation row.
    FailWithoutViolation,
    /// UNKNOWN without an explanation.
    UnknownWithoutRow,
}

impl fmt::Display for Unexplained {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Unexplained::FailWithoutViolation => "status FAIL has no violation row",
            Unexplained::UnknownWithoutRow => "status UNKNOWN has no row that explains it",
        })
    }
}
