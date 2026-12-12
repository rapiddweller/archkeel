// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The hold of a scan that left test sources out without a stated scope (AD-1119).

use archkeel_store::Ingested;

/// AD-1119: a scan that left test sources out because the config states no scope holds the verdict. A file
/// that the naming rule took for a test can hold the only violation, so the run cannot read PASS.
pub(crate) fn test_scope_hold(implicit_test_exclusion: bool, reply: &Ingested) -> Option<String> {
    let excluded = &reply.reply().facts.excluded_sources;
    let first: Vec<&str> = excluded
        .iter()
        .take(3)
        .map(|file| file.path.as_str())
        .collect();
    (implicit_test_exclusion && !excluded.is_empty()).then(|| {
        format!(
            "implicit test exclusion hides {} files ({}): the config states no exclude_test_sources, \
             so the verdict is held; state it in archkeel.toml to decide the scope",
            excluded.len(),
            first.join(", ")
        )
    })
}
