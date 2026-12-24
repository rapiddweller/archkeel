// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The byte read of one file up to a budget. It knows no read scope and no `SourceTree`:
//! `SourceTree::load` resolves and admits the path first, and it is the only caller.

use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Why a bounded read gives no bytes.
pub(crate) enum Miss {
    /// The file is over the budget of the read.
    Over,
    /// The read scope resolves no file.
    Missing,
    /// The file cannot be opened or read.
    Unreadable,
}

/// The bytes of the file at `path`, up to `budget` bytes.
pub(crate) fn read_file(path: &Path, budget: u64) -> Result<Vec<u8>, Miss> {
    let mut raw = Vec::new();
    File::open(path)
        .and_then(|file| file.take(budget.saturating_add(1)).read_to_end(&mut raw))
        .map_err(|_| Miss::Unreadable)?;
    if raw.len() as u64 > budget {
        return Err(Miss::Over);
    }
    Ok(raw)
}
