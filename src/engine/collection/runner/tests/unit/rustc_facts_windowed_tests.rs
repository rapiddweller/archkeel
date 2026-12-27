// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use archkeel_facts::data::{OperationAnchor, RuntimeSite};
use archkeel_facts::door::{Configuration, Site};
use archkeel_facts::ids::EvidenceId;
use archkeel_facts::indirect_calls::{IndirectCall, IndirectKind, IndirectSite};
use archkeel_facts::type_reach::Config;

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
        target_kind: None,
        other_crate: false,
        source: "app".to_owned(),
        evidence: id.to_owned(),
        identity: None,
        used,
    }
}

fn window(file: &str, line: u64, col: u64) -> IndirectCall {
    let anchor = OperationAnchor::of("run", "callback()").unwrap();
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
        module: Some("app".to_owned()),
        kinds: BTreeSet::from([IndirectKind::FnPointer]),
        operations: BTreeSet::new(),
        witness: Some("verified".to_owned()),
        window_kind: Some(archkeel_facts::data::RuntimeSiteKind::RustDispatch),
        runtime_site: RuntimeSite::exact(file, "app", anchor, "callback()"),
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
        provenance: None,
        complete: true,
        milliseconds: None,
        sites: vec![window("a.rs", 3, 4)],
    };
    let configured = BTreeMap::from([(
        "default".to_owned(),
        BTreeSet::from([calls.sites[0].site.clone()]),
    )]);
    drop_windowed(&mut written, &evidence, &calls, &configured);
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

#[test]
fn a_release_window_does_not_remove_check_or_other_configuration_gaps() {
    let closure = || Use::Unresolved(UnresolvedCause::ClosureCall);
    let mut written = WrittenSites {
        platform_coverage: Vec::new(),
        complete: true,
        unavailable: None,
        configurations: [
            Config::Default.analysis_name(),
            Config::Default.cfg_name(),
            Config::AllFeatures.analysis_name(),
        ]
        .into_iter()
        .map(|name| Configuration {
            name,
            bindings: Vec::new(),
            sites: vec![row("same", closure())],
        })
        .collect(),
    };
    let calls = IndirectCalls {
        provenance: None,
        complete: true,
        milliseconds: None,
        sites: vec![window("a.rs", 3, 4)],
    };
    let configured = BTreeMap::from([(
        Config::Default.analysis_name(),
        BTreeSet::from([calls.sites[0].site.clone()]),
    )]);
    drop_windowed(
        &mut written,
        &[evidence("same", "a.rs", 3, 4)],
        &calls,
        &configured,
    );
    assert!(written.configurations[0].sites.is_empty());
    assert_eq!(written.configurations[1].sites.len(), 1);
    assert_eq!(written.configurations[2].sites.len(), 1);
}

#[test]
fn an_unbound_window_does_not_remove_a_gap() {
    let closure = || Use::Unresolved(UnresolvedCause::ClosureCall);
    for (module, witness, has_runtime_site) in [
        (None, Some("verified".to_owned()), true),
        (Some("other".to_owned()), Some("verified".to_owned()), true),
        (Some("app".to_owned()), None, true),
        (Some("app".to_owned()), Some("verified".to_owned()), false),
    ] {
        let mut written = WrittenSites {
            platform_coverage: Vec::new(),
            complete: true,
            unavailable: None,
            configurations: vec![Configuration {
                name: "default".to_owned(),
                bindings: Vec::new(),
                sites: vec![row("same", closure())],
            }],
        };
        let mut call = window("a.rs", 3, 4);
        call.module = module;
        call.witness = witness;
        if !has_runtime_site {
            call.runtime_site = None;
        }
        let configured =
            BTreeMap::from([("default".to_owned(), BTreeSet::from([call.site.clone()]))]);
        let calls = IndirectCalls {
            provenance: None,
            complete: true,
            milliseconds: None,
            sites: vec![call],
        };
        drop_windowed(
            &mut written,
            &[evidence("same", "a.rs", 3, 4)],
            &calls,
            &configured,
        );
        assert_eq!(written.configurations[0].sites.len(), 1);
    }
}
