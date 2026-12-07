// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The join over synthetic graphs: the golden graph, and a second part with no module of its own.

use super::*;
use crate::edges::tests::golden;
use crate::gaps::Window;
use crate::ids::Table;

/// The golden graph: the first part.
fn first() -> Graph {
    let reply = golden().expect("the golden reply");
    Graph::recorded(&reply.facts, Settings::default()).expect("the graph")
}

/// A second part of the same profile that holds no module and no import of its own.
fn second() -> Graph {
    let mut part = first();
    part.modules = Table::of_rows(Vec::new()).expect("a table");
    part.packages = Table::of_rows(Vec::new()).expect("a table");
    part.imports = Vec::new();
    part.module_edges = Vec::new();
    part.package_edges = Vec::new();
    part
}

fn runtime_of(a: Runtime, b: Runtime) -> Runtime {
    let (mut one, mut two) = (first(), second());
    one.observed.runtime = a;
    two.observed.runtime = b;
    Graph::join(vec![one, two])
        .expect("the parts join")
        .observed
        .runtime
}

#[test]
fn parts_of_two_profiles_are_refused_by_name() {
    let one = first();
    let mut two = second();
    two.settings = Settings::new(String::new(), "another-profile".to_owned(), Vec::new());
    assert_eq!(
        Graph::join(vec![one, two]).err(),
        Some(JoinRefusal::ProfileMismatch { parts: [0, 1] })
    );
}

#[test]
fn a_part_with_one_import_set_per_build_configuration_is_refused_by_name() {
    let one = first();
    let mut two = second();
    two.configuration_imports = Some(std::iter::once(0..0).collect());
    assert_eq!(
        Graph::join(vec![one, two]).err(),
        Some(JoinRefusal::PerConfigurationImports { part: 1 })
    );
}

#[test]
fn the_joined_runtime_reads_the_worst_part_in_either_order() {
    use Runtime::{Mismatch, Satisfied, Unread};
    assert_eq!(runtime_of(Satisfied, Satisfied), Satisfied);
    assert_eq!(runtime_of(Satisfied, Unread), Unread);
    assert_eq!(runtime_of(Unread, Satisfied), Unread);
    assert_eq!(runtime_of(Unread, Mismatch), Mismatch);
    assert_eq!(runtime_of(Mismatch, Satisfied), Mismatch);
    assert_eq!(runtime_of(Satisfied, Mismatch), Mismatch);
}

#[test]
fn a_window_and_an_undecided_loader_site_of_one_part_stay_in_the_joined_graph() {
    let one = first();
    let mut two = second();
    two.windows.insert(
        "WINDOW-1".to_owned(),
        Window {
            id: "WINDOW-1".to_owned(),
            cause: "exec".to_owned(),
            action: "replace it",
            evidence: Vec::new(),
            file: None,
            line: None,
            window_kind: None,
            runtime_site: None,
            origin: crate::gaps::WindowOrigin::Gap {
                id: "GAP-1".to_owned(),
            },
            source_module: None,
            diagnosis: None,
        },
    );
    two.observed.runtime_load_gaps = vec!["SITE-1".to_owned()];
    let joined = Graph::join(vec![one, two]).expect("the parts join");
    assert!(joined.windows.contains_key("WINDOW-1"));
    assert_eq!(joined.observed.runtime_load_gaps, ["SITE-1"]);
}

#[test]
fn a_joined_graph_lacks_the_written_doors_of_a_profile_that_requires_them() {
    let mut one = first();
    let mut two = second();
    one.observed.analysis.written_sites_required = true;
    two.observed.analysis.written_sites_required = true;
    // One part keeps its doors, whatever its profile requires.
    assert!(!one.authority_lost(Authority::WrittenDoors));
    let joined = Graph::join(vec![one, two]).expect("the parts join");
    assert!(joined.is_joined());
    assert!(joined.authority_lost(Authority::WrittenDoors));
    assert!(joined.authority_lost(Authority::PublicItems));
    assert!(joined.authority_lost(Authority::ConstructEvidence));
    // A profile that does not require written doors loses none.
    let (a, b) = (first(), second());
    assert!(!Graph::join(vec![a, b])
        .expect("the parts join")
        .authority_lost(Authority::WrittenDoors));
}

#[test]
fn a_part_with_page_loads_is_refused_by_name_and_never_dropped() {
    let one = first();
    let mut two = second();
    two.observed.page_loads = Some(Vec::new());
    assert_eq!(
        Graph::join(vec![one, two]).err(),
        Some(JoinRefusal::PerPartAuthority {
            part: 1,
            authority: "page loads"
        })
    );
}
