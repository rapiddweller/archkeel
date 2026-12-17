// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bound the additional CPython validation work for one file.

pub(crate) const MAX_WORK: usize = 2_000_000;

pub(crate) struct Work {
    #[cfg(test)]
    limit: usize,
    left: usize,
    exceeded: bool,
}

impl Work {
    pub(crate) fn new() -> Self {
        Self::with_limit(MAX_WORK)
    }

    pub(crate) fn with_limit(limit: usize) -> Self {
        Self {
            #[cfg(test)]
            limit,
            left: limit,
            exceeded: false,
        }
    }

    pub(crate) fn charge(&mut self, count: usize) -> bool {
        match self.left.checked_sub(count) {
            Some(left) => {
                self.left = left;
                true
            }
            None => {
                self.left = 0;
                self.exceeded = true;
                false
            }
        }
    }

    pub(crate) fn failure(&self) -> Option<&'static str> {
        self.exceeded
            .then_some("CPython validation work limit exceeded")
    }

    #[cfg(test)]
    pub(crate) fn used(&self) -> usize {
        self.limit.saturating_sub(self.left)
    }
}

#[cfg(test)]
#[path = "../tests/unit/work_tests.rs"]
mod tests;
