// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::envelope::Profile;

use super::*;
use crate::gaps::Window;
use crate::graph::join::tests::{first, other_profile, second};
use crate::graph_join::JoinRefusal;

fn with_window(mut part: Graph) -> Graph {
    let id = String::from("WINDOW-1");
    part.windows.insert(
        id.clone(),
        Window {
            id,
            cause: "exec".to_owned(),
            action: "replace it",
            evidence: Vec::new(),
            file: None,
            line: None,
            window_kind: None,
            own_state_write: false,
            runtime_site: None,
            origin: crate::gaps::WindowOrigin::Gap {
                id: "GAP-1".to_owned(),
            },
            source_module: None,
            diagnosis: None,
        },
    );
    part
}

#[test]
fn a_window_and_an_undecided_loader_site_of_one_part_stay_in_the_joined_graph() {
    let mut two = with_window(second());
    two.observed.runtime_load_gaps = vec!["SITE-1".to_owned()];
    let joined = Graph::join(vec![first(), two]).expect("the parts join");
    assert!(joined.windows.contains_key("WINDOW-1"));
    assert_eq!(joined.observed.runtime_load_gaps, ["SITE-1"]);
}

#[test]
fn duplicate_windows_cannot_overwrite_another_parts_proof() {
    for part in [second(), other_profile(Profile::Python, "py.main")] {
        assert!(matches!(
            Graph::join(vec![with_window(first()), with_window(part)]),
            Err(JoinRefusal::DuplicateWindow(id)) if id == "WINDOW-1"
        ));
    }
}

#[test]
fn module_part_is_explicit_and_survives_the_existing_join() {
    let one = first();
    let name = one.modules.iter().next().unwrap().1.name().to_owned();
    assert_eq!(one.part_of_module(&name), None);
    let one = one.with_part("first");
    assert_eq!(one.part_of_module(&name), Some("first"));
    assert_eq!(
        first()
            .with_part("first")
            .with_part("other")
            .part_of_module(&name),
        None
    );
    let two = other_profile(Profile::Python, "py.main").with_part("second");
    let joined = Graph::join(vec![one, two]).expect("parts join");
    assert_eq!(joined.part_of_module(&name), Some("first"));
    assert_eq!(joined.part_of_module("py.main"), Some("second"));
    assert_eq!(joined.part_of_module("absent"), None);
    let same_profile = Graph::join(vec![
        first().with_part("first"),
        other_profile(Profile::TypeScript, "other.main").with_part("second"),
    ])
    .expect("same profile joins");
    assert_eq!(same_profile.part_of_module(&name), Some("first"));
    assert_eq!(same_profile.part_of_module("other.main"), Some("second"));
    let collision = Graph::join(vec![
        other_profile(Profile::Python, "same").with_part("first"),
        other_profile(Profile::Rust, "same").with_part("second"),
    ]);
    assert!(matches!(
        collision,
        Err(JoinRefusal::DuplicateModule { .. })
    ));
}

#[test]
fn import_and_evidence_parts_are_separate_and_collisions_are_unknown() {
    let mut first_part = first();
    first_part.import_parts = identities(["same", "duplicate", "duplicate"].into_iter());
    first_part.evidence_parts = identities(["same", "other"].into_iter());
    assert_eq!(first_part.part_of_import("same"), None);
    assert_eq!(first_part.part_of_evidence("same"), None);
    let first_part = first_part.with_part("one");
    assert_eq!(first_part.part_of_import("same"), Some("one"));
    assert_eq!(first_part.part_of_import("duplicate"), None);
    assert_eq!(first_part.part_of_evidence("same"), Some("one"));
    assert_eq!(first_part.part_of_evidence("absent"), None);
    let mut second_part = other_profile(Profile::Python, "py.other");
    second_part.import_parts = identities(["same", "evidence-only"].into_iter());
    second_part.evidence_parts = identities(["evidence-only"].into_iter());
    let joined = Graph::join(vec![first_part, second_part.with_part("two")]).expect("join");
    assert_eq!(joined.part_of_import("same"), None);
    assert_eq!(joined.part_of_evidence("same"), Some("one"));
    assert_eq!(joined.part_of_import("evidence-only"), Some("two"));
    assert_eq!(joined.part_of_evidence("evidence-only"), Some("two"));
    assert_eq!(joined.part_of_import("duplicate"), None);
    assert_eq!(joined.part_of_evidence("other"), Some("one"));
}

#[test]
fn collector_graph_retains_real_import_and_evidence_identities() {
    let graph = first();
    let import = graph
        .imports()
        .iter()
        .find(|row| graph.import_parts.contains_key(row.id()))
        .expect("recorded import")
        .id()
        .to_owned();
    let evidence = graph
        .evidence_parts
        .keys()
        .next()
        .expect("recorded evidence")
        .clone();
    assert_eq!(graph.part_of_import(&import), None);
    assert_eq!(graph.part_of_evidence(&evidence), None);
    let graph = graph.with_part("one");
    assert_eq!(graph.part_of_import(&import), Some("one"));
    assert_eq!(graph.part_of_evidence(&evidence), Some("one"));
}

#[test]
fn missing_conflicting_and_repeated_parts_stay_unknown() {
    let graph = first();
    let id = graph.import_parts.keys().next().expect("import").clone();
    assert_eq!(first().with_part("").part_of_import(&id), None);
    assert_eq!(
        first()
            .with_part("one")
            .with_part("two")
            .with_part("one")
            .part_of_import(&id),
        None
    );
    let mut other = other_profile(Profile::Python, "py.other");
    other.import_parts = graph.import_parts.clone();
    let joined = Graph::join(vec![graph.with_part("one"), other.with_part("one")]).expect("join");
    assert_eq!(joined.part_of_import(&id), None);
}

#[test]
fn targets_are_bound_to_parts_and_same_part_collisions_are_unknown() {
    let first_graph = first();
    let import = first_graph
        .imports
        .iter()
        .find(|row| {
            !row.declared()
                && first_graph
                    .source_targets
                    .get(row.id())
                    .is_some_and(Option::is_some)
        })
        .expect("recorded import");
    let id = import.id().to_owned();
    let target = first_graph.source_targets[&id].as_ref().unwrap().clone();
    let mut copied = import.clone();
    copied.source_module = "py.other".to_owned();
    let mut other = other_profile(Profile::Python, "py.other");
    other.imports.push(copied);
    let different = Target::Builtin {
        import_id: target.import_id().clone(),
        name: "other".to_owned(),
    };
    other
        .source_targets
        .insert(id.clone(), Some(different.clone()));
    let joined =
        Graph::join(vec![first_graph.with_part("one"), other.with_part("two")]).expect("join");
    assert_eq!(joined.part_of_import(&id), None);
    assert_eq!(joined.target_of_import("one", &id), Some(&target));
    assert_eq!(joined.target_of_import("two", &id), Some(&different));
    assert_eq!(joined.target_of_import("missing", &id), None);
    let mut parts = joined
        .imports()
        .iter()
        .filter(|row| row.id() == id)
        .filter_map(|row| row.origin_part())
        .collect::<Vec<_>>();
    parts.sort_unstable();
    assert_eq!(parts, ["one", "two"]);

    let mut same = other_profile(Profile::Python, "py.other");
    same.source_targets.insert(id.clone(), Some(different));
    let joined = Graph::join(vec![first().with_part("one"), same.with_part("one")]).expect("join");
    assert_eq!(joined.target_of_import("one", &id), None);
    assert_eq!(first().target_of_import("one", &id), None);

    let mut missing = other_profile(Profile::Python, "py.other");
    let mut missing_import = first()
        .imports
        .iter()
        .find(|row| row.id() == id)
        .unwrap()
        .clone();
    missing_import.source_module = "py.other".to_owned();
    missing.imports.push(missing_import);
    missing.source_targets.remove(&id);
    let joined =
        Graph::join(vec![first().with_part("one"), missing.with_part("one")]).expect("join");
    assert_eq!(joined.target_of_import("one", &id), None);
}

#[test]
fn compiler_site_keeps_explicit_part_without_a_collector_target() {
    let mut graph = first();
    let mut site = graph.imports[0].clone();
    site.id = "SITE-synthetic".to_owned();
    site.declared = false;
    graph.imports.push(site);
    graph
        .import_parts
        .insert("SITE-synthetic".to_owned(), Origin::Unbound);
    let graph = graph.with_part("compiler");
    let site = graph
        .imports()
        .iter()
        .find(|row| row.id() == "SITE-synthetic")
        .unwrap();
    assert_eq!(site.origin_part(), Some("compiler"));
    assert_eq!(graph.target_of_import("compiler", site.id()), None);
}
