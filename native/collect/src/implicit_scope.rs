// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The hold of a scan that left test sources out without a stated scope (AD-1119).

use crate::Scanned;

impl Scanned {
    /// AD-1119: a scan that left test sources out because the config states no scope holds the verdict. A file
    /// that the naming rule took for a test can hold the only violation, so the run cannot read PASS.
    pub fn test_scope_hold(&self) -> Option<String> {
        let excluded = &self.reply.reply().facts.excluded_sources;
        let first: Vec<&str> = excluded
            .iter()
            .take(3)
            .map(|file| file.path.as_str())
            .collect();
        (self.implicit_test_exclusion && !excluded.is_empty()).then(|| {
            format!(
                "implicit test exclusion hides {} files ({}): the config states no exclude_test_sources, \
                 so the verdict is held; state it in archkeel.toml to decide the scope",
                excluded.len(),
                first.join(", ")
            )
        })
    }
}
