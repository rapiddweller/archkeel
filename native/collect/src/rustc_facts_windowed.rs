// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A written call that the run time chooses is one window, not a second gap (AD-2260).

use archkeel_facts::door::{UnresolvedCause, Use, WrittenSites};
use archkeel_facts::envelope::Evidence;
use archkeel_facts::indirect_calls::IndirectCalls;
use std::collections::BTreeSet;

/// Remove the `closure_call` row of a site where the MIR inventory holds an indirect call at the same file, line
/// and column. A row without that window stays, so a form that the MIR projection misses keeps its gap.
pub(super) fn drop_windowed(
    written: &mut WrittenSites,
    evidence: &[Evidence],
    calls: &IndirectCalls,
) {
    let windows: BTreeSet<_> = calls
        .sites
        .iter()
        .map(|call| (call.site.file.as_str(), call.site.line, call.site.col))
        .collect();
    let at: BTreeSet<_> = evidence
        .iter()
        .filter(|entry| {
            u64::try_from(entry.line)
                .ok()
                .zip(u64::try_from(entry.column).ok())
                .is_some_and(|(line, col)| windows.contains(&(entry.file.as_str(), line, col)))
        })
        .map(|entry| entry.id.as_str())
        .collect();
    for config in &mut written.configurations {
        config.sites.retain(|site| {
            site.used != Use::Unresolved(UnresolvedCause::ClosureCall)
                || !at.contains(site.evidence.as_str())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use archkeel_facts::door::{Configuration, Site};
    use archkeel_facts::ids::EvidenceId;
    use archkeel_facts::indirect_calls::{IndirectCall, IndirectKind, IndirectSite};

    fn evidence(id: &str, file: &str, line: i64, column: i64) -> Evidence {
        Evidence {
            id: EvidenceId::new(id),
            file: file.to_owned(),
            line,
            end_line: line,
            column,
            excerpt: String::new(),
        }
    }

    fn row(id: &str, used: Use) -> Site {
        Site {
            source: "app".to_owned(),
            evidence: id.to_owned(),
            identity: None,
            used,
        }
    }

    fn window(file: &str, line: u64, col: u64) -> IndirectCall {
        IndirectCall {
            site: IndirectSite {
                caller: "app".to_owned(),
                owner_file: file.to_owned(),
                file: file.to_owned(),
                line,
                col,
                end_line: line,
                end_col: col + 3,
            },
            module: None,
            kinds: BTreeSet::from([IndirectKind::FnPointer]),
            witness: None,
        }
    }

    /// A row drops only with a window at the same file, line and column. Any other row stays.
    #[test]
    fn a_closure_call_row_drops_only_where_the_window_is_at_the_same_site() {
        let closure = || Use::Unresolved(UnresolvedCause::ClosureCall);
        let mut written = WrittenSites {
            platform_coverage: Vec::new(),
            complete: true,
            unavailable: None,
            configurations: vec![Configuration {
                name: "default".to_owned(),
                bindings: Vec::new(),
                sites: vec![
                    row("same", closure()),
                    row("other_column", closure()),
                    row("other_line", closure()),
                    row("other_file", closure()),
                    row("no_window", closure()),
                    row(
                        "other_cause",
                        Use::Unresolved(UnresolvedCause::UnresolvedOperation),
                    ),
                ],
            }],
        };
        let evidence = [
            evidence("same", "a.rs", 3, 4),
            evidence("other_column", "a.rs", 3, 5),
            evidence("other_line", "a.rs", 4, 4),
            evidence("other_file", "b.rs", 3, 4),
            evidence("other_cause", "a.rs", 3, 4),
        ];
        let calls = IndirectCalls {
            complete: true,
            milliseconds: None,
            sites: vec![window("a.rs", 3, 4)],
            external_sites: 0,
        };
        drop_windowed(&mut written, &evidence, &calls);
        let kept: Vec<_> = written.configurations[0]
            .sites
            .iter()
            .map(|site| site.evidence.as_str())
            .collect();
        assert_eq!(
            kept,
            [
                "other_column",
                "other_line",
                "other_file",
                "no_window",
                "other_cause"
            ]
        );
    }
}
