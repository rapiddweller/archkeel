// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A written call that the run time chooses is one window, not a second gap (AD-2260).

use archkeel_facts::door::{UnresolvedCause, Use, WrittenSites};
use archkeel_facts::envelope::Evidence;
use archkeel_facts::indirect_calls::{IndirectCalls, IndirectSite};
use std::collections::{BTreeMap, BTreeSet};

/// A window replaces a closure gap only for the same configuration, source module and location.
pub(super) fn drop_windowed(
    written: &mut WrittenSites,
    evidence: &[Evidence],
    calls: &IndirectCalls,
    configured: &BTreeMap<String, BTreeSet<IndirectSite>>,
) {
    if configured.is_empty() || calls.sites.is_empty() {
        return;
    }
    let locations: BTreeMap<_, _> = evidence
        .iter()
        .filter_map(|entry| {
            let line = u64::try_from(entry.line).ok()?;
            let column = u64::try_from(entry.column).ok()?;
            Some((entry.id.as_str(), (entry.file.as_str(), line, column)))
        })
        .collect();
    for config in &mut written.configurations {
        let Some(sites) = configured.get(&config.name) else {
            continue;
        };
        let windows: BTreeSet<_> = calls
            .sites
            .iter()
            .filter(|call| {
                sites.contains(&call.site) && call.witness.is_some() && call.runtime_site.is_some()
            })
            .filter_map(|call| {
                Some((
                    call.module.as_deref()?,
                    call.site.file.as_str(),
                    call.site.line,
                    call.site.col,
                ))
            })
            .collect();
        config.sites.retain(|site| {
            site.used != Use::Unresolved(UnresolvedCause::ClosureCall)
                || !locations
                    .get(site.evidence.as_str())
                    .is_some_and(|&(file, line, col)| {
                        windows.contains(&(site.source.as_str(), file, line, col))
                    })
        });
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/rustc_facts_windowed_tests.rs"]
mod tests;
