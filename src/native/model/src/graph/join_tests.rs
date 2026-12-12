// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The join over synthetic graphs: the golden graph, and a second part with no module of its own.

use super::*;
use crate::edges::tests::golden;
use crate::gaps::Window;
use crate::graph::Authority;
use crate::ids::Table;
use crate::settings::Settings;

/// The golden graph: the first part.
pub(crate) fn first() -> Graph {
    let reply = golden().expect("the golden reply");
    Graph::recorded(&reply.facts, Settings::default()).expect("the graph")
}

/// A second part of the same profile that holds no module and no import of its own.
pub(crate) fn second() -> Graph {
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

/// A part of another profile with one module of its own.
pub(crate) fn other_profile(profile: &str, module: &str) -> Graph {
    let mut part = first();
    part.settings = Settings::new(String::new(), profile.to_owned(), Vec::new());
    let rows: Vec<_> = part
        .modules
        .iter()
        .take(1)
        .map(|(_, row)| row.renamed(module))
        .collect();
    part.modules = Table::of_rows(rows).expect("a table");
    part.imports = Vec::new();
    part
}

#[test]
fn parts_of_two_profiles_join_into_one_topology_and_keep_the_graph_of_each_profile() {
    let python = other_profile("python", "py.main");
    let typescript = first();
    let ts_module = typescript
        .modules
        .iter()
        .next()
        .map(|(_, row)| row.name().to_owned())
        .unwrap();
    let joined = Graph::join(vec![typescript, python]).expect("the profiles join");
    assert!(joined.is_mixed());
    assert_eq!(joined.profile_names(), ["", "python"]);
    // Every module carries the profile of its part, and the evidence of a profile is its own graph.
    assert_eq!(joined.profile_of("py.main"), Some("python"));
    assert_eq!(joined.profile_of(&ts_module), Some(""));
    assert_eq!(
        joined
            .profile_graph("python")
            .map(|g| g.modules().iter().count()),
        Some(1)
    );
    assert!(joined.profile_graph("rust").is_none());
    // The union holds the modules of both, and a module that two profiles hold is refused.
    assert!(joined
        .modules()
        .iter()
        .any(|(_, row)| row.name() == "py.main"));
    let clash = Graph::join(vec![
        other_profile("python", "x.y"),
        other_profile("rust", "x.y"),
    ]);
    assert!(matches!(clash, Err(JoinRefusal::DuplicateModule { .. })));
}

#[test]
fn a_graph_of_one_profile_is_not_mixed_and_answers_for_its_profile() {
    let one = Graph::join(vec![first(), second()]).expect("the parts join");
    assert!(!one.is_mixed());
    assert_eq!(one.profile_names(), [""]);
    assert!(one.profile_graph("").is_some());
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
    // A profile that does not require written doors loses none.
    let (a, b) = (first(), second());
    assert!(!Graph::join(vec![a, b])
        .expect("the parts join")
        .authority_lost(Authority::WrittenDoors));
}

#[test]
fn the_page_loads_of_every_part_are_kept() {
    use archkeel_facts::page_load::{PageLoad, PageLoadTarget};
    let load = |page: &str| PageLoad {
        page: page.to_owned(),
        source: "index.html".to_owned(),
        line: 1,
        url: None,
        target: PageLoadTarget::Unresolved("not decided".to_owned()),
    };
    let mut one = first();
    let mut two = second();
    one.observed.page_loads = Some(vec![load("a.html")]);
    two.observed.page_loads = Some(vec![load("b.html")]);
    let joined = Graph::join(vec![one, two]).expect("the parts join");
    let pages: Vec<&str> = joined
        .observed
        .page_loads
        .iter()
        .flatten()
        .map(|load| load.page.as_str())
        .collect();
    assert_eq!(pages, ["a.html", "b.html"]);
    // No part states page loads: the joined graph states none.
    let none = Graph::join(vec![first(), second()]).expect("the parts join");
    assert!(none.observed.page_loads.is_none());
}

#[test]
fn profile_limits_join_when_every_part_states_the_same_and_are_absent_otherwise() {
    use archkeel_facts::envelope::{LimitSupport, ProfileLimits};
    let limits = |support| ProfileLimits {
        dependency_symbols: support,
        interface_boundary: support,
        publication_surface: support,
    };
    let joined = |a: Option<ProfileLimits>, b: Option<ProfileLimits>| {
        let (mut one, mut two) = (first(), second());
        one.observed.profile_limits = a;
        two.observed.profile_limits = b;
        Graph::join(vec![one, two]).expect("the parts join")
    };
    let supported = limits(LimitSupport::Supported);
    let unsupported = limits(LimitSupport::Unsupported);
    assert_eq!(
        joined(Some(supported), Some(supported))
            .observed
            .profile_limits,
        Some(supported)
    );
    assert!(!joined(Some(supported), Some(supported)).authority_lost(Authority::ProfileLimits));
    let differ = joined(Some(supported), Some(unsupported));
    assert!(
        differ.observed.profile_limits.is_none() && differ.authority_lost(Authority::ProfileLimits)
    );
    let silent = joined(Some(supported), None);
    assert!(
        silent.observed.profile_limits.is_none() && silent.authority_lost(Authority::ProfileLimits)
    );
}

#[test]
fn declared_trojan_horse_reach_of_a_part_is_a_lost_authority() {
    use crate::door_reach::{Applied, TrojanHorses};
    let applied = Applied {
        id: "D-1".to_owned(),
        rationale: "The text is a formula of numbers.".to_owned(),
        gap: "UNKNOWN-1".to_owned(),
        module: "p.a".to_owned(),
        form: None,
        label: "loader".to_owned(),
        line: 12,
        loads: Vec::new(),
        edges: Vec::new(),
        changes: Vec::new(),
        user_code: false,
        covered: Vec::new(),
        effect: None,
        stated: archkeel_facts::data::GapEffect::EveryModule,
    };
    let mut one = first();
    one.trojan_horses = TrojanHorses::from_decisions([(applied, Vec::new())], Vec::new());
    let joined = Graph::join(vec![one, second()]).expect("the parts join");
    assert!(joined.authority_lost(Authority::TrojanHorseReach));
    // No part declared reach: nothing is lost.
    let plain = Graph::join(vec![first(), second()]).expect("the parts join");
    assert!(!plain.authority_lost(Authority::TrojanHorseReach));
}

#[test]
fn a_page_load_gap_of_one_part_is_still_a_gap_of_the_page_boundary_in_the_joined_graph() {
    use crate::page_boundary::PageBoundary;
    use archkeel_facts::page_load::{PageLoad, PageLoadTarget};
    let door_rules = || {
        let mut part = first();
        part.settings = part
            .settings
            .clone()
            .with_door_rules(true)
            .with_producer(crate::settings::Producer::Trusted);
        part
    };
    let (mut one, mut two) = (door_rules(), door_rules());
    two.modules = Table::of_rows(Vec::new()).expect("a table");
    two.packages = Table::of_rows(Vec::new()).expect("a table");
    two.imports = Vec::new();
    one.observed.page_loads = Some(vec![PageLoad {
        page: "index.html".to_owned(),
        source: "index.html".to_owned(),
        line: 3,
        url: None,
        target: PageLoadTarget::Unresolved("not decided".to_owned()),
    }]);
    let alone = PageBoundary::read(&one, None);
    assert_eq!(alone.gaps.len(), 1);
    let joined = Graph::join(vec![one, two]).expect("the parts join");
    assert_eq!(PageBoundary::read(&joined, None).gaps.len(), 1);
}

#[test]
fn a_stream_is_complete_only_when_every_part_covers_it_and_the_worse_state_wins() {
    use archkeel_facts::envelope::{CollectionState::*, ScopeStates};
    assert_eq!(worse_state(Complete, Complete), Complete);
    assert_eq!(worse_state(Complete, Partial), Partial);
    assert_eq!(worse_state(Partial, Complete), Partial);
    assert_eq!(worse_state(Partial, NotRequested), NotRequested);
    assert_eq!(worse_state(Unsupported, Complete), Unsupported);
    assert_eq!(worse_state(Complete, Unsupported), Unsupported);
    let states = |source, windows| {
        Some(ScopeStates {
            source,
            windows,
            source_calls: Complete,
        })
    };
    let joined = |a, b| {
        let (mut one, mut two) = (first(), second());
        one.observed.scope_states = a;
        two.observed.scope_states = b;
        Graph::join(vec![one, two])
            .expect("the parts join")
            .observed
            .scope_states
    };
    assert_eq!(
        joined(states(Complete, Complete), states(Complete, Partial)),
        states(Complete, Partial)
    );
    // A part that states no collection state leaves none: nothing states that the system is covered.
    assert_eq!(joined(states(Complete, Complete), None), None);
}

#[test]
fn the_system_is_linked_only_when_every_part_is() {
    let linked = |a, b| {
        let (mut one, mut two) = (first(), second());
        one.linked = a;
        two.linked = b;
        Graph::join(vec![one, two])
            .expect("the parts join")
            .linked()
    };
    assert!(linked(true, true));
    assert!(!linked(true, false));
    assert!(!linked(false, true));
}

#[test]
fn the_construct_evidence_of_the_parts_is_united_with_the_stricter_support_and_a_conjunction_of_the_flags(
) {
    use archkeel_facts::envelope::ConstructSupport::{Partial, Supported, Unsupported};
    let part = |unseen: &str, support, measured, limit: Option<Reason>| {
        let mut part = if unseen == "m.a" { first() } else { second() };
        part.constructs.unseen = vec![(unseen.to_owned(), "assert".to_owned())];
        part.constructs.capabilities = vec![("assert".to_owned(), support)];
        part.constructs.constructs_measured = measured;
        part.constructs.limit = limit;
        part
    };
    let joined = Graph::join(vec![
        part("m.a", Supported, true, None),
        part("m.b", Partial, true, None),
    ])
    .expect("the parts join");
    let found = &joined.constructs;
    assert_eq!(found.unseen.len(), 2);
    // The stricter support wins, in either order.
    assert_eq!(found.capabilities, [("assert".to_owned(), Partial)]);
    let flipped = Graph::join(vec![
        part("m.a", Unsupported, true, None),
        part("m.b", Supported, true, None),
    ])
    .expect("the parts join");
    assert_eq!(
        flipped.constructs.capabilities,
        [("assert".to_owned(), Unsupported)]
    );
    // The evidence is whole only when every part measured it; the first limit stays.
    assert!(found.constructs_measured && !joined.authority_lost(Authority::ConstructEvidence));
    let limited = Graph::join(vec![
        part("m.a", Supported, true, Some(Reason::TooManyRows("one"))),
        part("m.b", Supported, false, Some(Reason::TooManyRows("two"))),
    ])
    .expect("the parts join");
    assert!(
        !limited.constructs.constructs_measured
            && limited.authority_lost(Authority::ConstructEvidence)
    );
    assert_eq!(limited.constructs.limit, Some(Reason::TooManyRows("one")));
}

#[test]
fn the_public_items_of_the_parts_are_united_only_when_every_part_has_them() {
    use crate::published_items::PublicItem;
    let item = |module: &str| PublicItem {
        fact_id: format!("F-{module}"),
        module: module.to_owned(),
        name: "run".to_owned(),
        kind: archkeel_contract::PublicItemKind::Function,
        evidence: Vec::new(),
        named: true,
    };
    let (mut one, mut two) = (first(), second());
    one.published = Some(vec![item("m.a")]);
    two.published = Some(vec![item("m.b")]);
    let joined = Graph::join(vec![one, two]).expect("the parts join");
    let modules: Vec<&str> = joined
        .published
        .iter()
        .flatten()
        .map(|i| i.module.as_str())
        .collect();
    assert_eq!(modules, ["m.a", "m.b"]);
    assert!(!joined.authority_lost(Authority::PublicItems));
    // One part without them: the system has none, and the hold names it.
    let (mut one, two) = (first(), second());
    one.published = Some(vec![item("m.a")]);
    let partial = Graph::join(vec![one, two]).expect("the parts join");
    assert!(partial.published.is_none() && partial.authority_lost(Authority::PublicItems));
}

/// The mixed graph of a TypeScript part (profile `""`) and a Python part (profile `python`, module `py.main`) whose
/// capabilities, constructs and limits differ.
fn mixed() -> (Graph, String) {
    let mut typescript = first();
    typescript.observed.analysis.namespace_uses = false;
    typescript.observed.analysis.public_symbols = false;
    typescript.constructs.constructs_measured = false;
    let ts_module = typescript
        .modules
        .iter()
        .next()
        .map(|(_, row)| row.name().to_owned())
        .unwrap();
    let mut python = other_profile("python", "py.main");
    python.observed.analysis.namespace_uses = true;
    python.observed.analysis.public_symbols = true;
    python.constructs.constructs_measured = true;
    (
        Graph::join(vec![typescript, python]).expect("the profiles join"),
        ts_module,
    )
}

#[test]
fn a_module_reads_the_capabilities_of_its_own_profile() {
    let (graph, ts_module) = mixed();
    assert_eq!(
        graph.analysis_of("py.main").map(|a| a.namespace_uses),
        Some(true)
    );
    assert_eq!(
        graph.analysis_of(&ts_module).map(|a| a.namespace_uses),
        Some(false)
    );
    // A module of no profile has no capabilities: nothing is read from another profile in its place.
    assert!(graph.analysis_of("nowhere.module").is_none());
}

#[test]
fn a_capability_that_a_rule_needs_from_every_profile_and_a_requirement_of_any_profile_are_read_per_profile(
) {
    let (graph, _) = mixed();
    let single = first();
    assert!(!single.every_profile(|_| false));
    assert!(single.any_profile(|_| true));
    assert!(!graph.every_profile(|g| g.observed().analysis().public_symbols));
    assert!(graph.any_profile(|g| g.observed().analysis().public_symbols));
    assert!(graph.every_profile(|g| g.observed().analysis().cycle_scope
        == graph.profile_graphs[0].observed().analysis().cycle_scope));
}

#[test]
fn a_rule_over_a_source_reads_the_profiles_of_its_modules_and_no_other() {
    let (graph, ts_module) = mixed();
    let names = |found: Vec<&Graph>| {
        found
            .iter()
            .map(|g| g.settings.profile_name().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(graph.evidence_under("py")), ["python"]);
    assert_eq!(names(graph.evidence_under(&ts_module)), [""]);
    // A source that holds no module reads every profile.
    assert_eq!(names(graph.evidence_under("nowhere")).len(), 2);
    // The construct flags are the stricter of the profiles that the source ranges over.
    assert!(graph.constructs_under("py").constructs_measured);
    assert!(!graph.constructs_under(&ts_module).constructs_measured);
    assert!(!graph.constructs_under("nowhere").constructs_measured);
}

#[test]
fn an_authority_is_lost_by_the_profile_that_joined_parts_and_not_by_a_profile_of_one_part() {
    let mut ts_one = first();
    let mut ts_two = second();
    ts_one.observed.analysis.written_sites_required = true;
    ts_two.observed.analysis.written_sites_required = true;
    let python = other_profile("python", "py.main");
    let graph = Graph::join(vec![ts_one, ts_two, python]).expect("the profiles join");
    assert!(graph.is_mixed());
    // The TypeScript profile joined two parts: it lost its written doors; the Python profile has one part.
    assert!(graph.authority_lost(Authority::WrittenDoors));
    assert!(!graph
        .profile_graph("python")
        .unwrap()
        .authority_lost(Authority::WrittenDoors));
    assert!(graph
        .profile_graph("")
        .unwrap()
        .authority_lost(Authority::WrittenDoors));
}
