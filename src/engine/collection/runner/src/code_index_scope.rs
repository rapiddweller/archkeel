// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Expand a prepared scope with the test sources that a Code index reads.

use std::collections::BTreeSet;

use super::{config_resolve, request, CodeIndex, GitListing, LanguagePrepared, Prepared, Refusal};

impl LanguagePrepared {
    /// Expand the prepared scope for Discovery code indexing within the part directory.
    pub fn include_tests(
        &mut self,
        part_dir: &str,
        index: CodeIndex,
        listing: &GitListing,
    ) -> Result<(), Refusal> {
        self.include_project_tests(part_dir, &BTreeSet::new(), index, listing)
    }

    pub(super) fn include_project_tests(
        &mut self,
        part_dir: &str,
        project_dirs: &BTreeSet<String>,
        index: CodeIndex,
        listing: &GitListing,
    ) -> Result<(), Refusal> {
        let sources = config_resolve::code_index_sources(
            &self.root,
            &mut self.config,
            part_dir,
            project_dirs,
            listing,
            &mut self.producer,
        )?;
        // System Discovery starts from the same part configuration as verification.
        self.config.contract = None;
        self.config.exclude_test_sources = false;
        let mut ask = request(self.request.request.source.clone(), &self.config);
        self.producer.code_index(&mut ask.resolver, sources, index);
        self.request = Prepared::new(ask);
        Ok(())
    }
}
