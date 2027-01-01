// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read preparation counts from tests outside the runner.

/// The counters that tests outside this crate read.
impl crate::LanguagePrepared {
    /// Serialize `test-prep-count` assertions and count only increments from the calling thread.
    pub fn with_prep_counts<T>(run: impl FnOnce() -> T) -> T {
        super::with_prep_counts(run)
    }

    /// Number of `crate::repository::survey` calls recorded inside `with_prep_counts`.
    pub fn survey_count() -> usize {
        crate::repository::survey_count()
    }

    /// Number of `crate::git::head` calls recorded inside `with_prep_counts`.
    pub fn git_head_count() -> usize {
        crate::git::head_count()
    }

    /// Number of `crate::git::dirty` calls recorded inside `with_prep_counts`.
    pub fn git_dirty_count() -> usize {
        crate::git::dirty_count()
    }

    /// Number of full Git listings recorded inside `with_prep_counts`.
    pub fn git_listing_count() -> usize {
        crate::git::listing_count()
    }

    /// Number of `crate::repository::root_of` calls recorded inside `with_prep_counts`.
    pub fn root_resolution_count() -> usize {
        crate::repository::root_resolution_count()
    }

    /// Root contract filename read by the collector (exposed only for cross-crate consistency tests).
    pub fn contract_file() -> &'static str {
        crate::config::CONTRACT_FILE
    }
}
