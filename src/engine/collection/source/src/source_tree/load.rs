// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The one file read of `SourceTree`: resolve a path through the read scope, then read the file
//! up to a byte budget. `read` adds the digest of an input; `read_bounded` measures without one.

use std::fs::File;
use std::io::Read;

use super::SourceTree;

/// Why a bounded read gives no bytes.
pub(super) enum Miss {
    /// The file is over the budget of the read.
    Over,
    /// The read scope resolves no file, or the file cannot be read.
    Missing,
}

impl SourceTree {
    /// The bytes of the file `rel` up to `budget` bytes, for a caller that measures many files
    /// and needs no digest. The read is not recorded as an input, so no read compares it with the
    /// recorded inputs. `None` when the read scope resolves no file, or the file is over `budget`.
    pub fn read_bounded(&mut self, rel: &str, budget: u64) -> Option<Vec<u8>> {
        self.load(rel, budget).ok()
    }

    /// Resolve `rel` through the read scope and read the file, up to `budget` bytes.
    pub(super) fn load(&mut self, rel: &str, budget: u64) -> Result<Vec<u8>, Miss> {
        if !self.is_file(rel) {
            return Err(Miss::Missing);
        }
        let real = self.real(rel).ok_or(Miss::Missing)?;
        let mut raw = Vec::new();
        if File::open(self.absolute(&real))
            .and_then(|file| file.take(budget.saturating_add(1)).read_to_end(&mut raw))
            .is_err()
        {
            self.problems
                .insert(format!("Unreadable resolver input: {rel}"));
            return Err(Miss::Missing);
        }
        if raw.len() as u64 > budget {
            return Err(Miss::Over);
        }
        Ok(raw)
    }
}
