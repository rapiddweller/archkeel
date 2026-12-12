// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Directory ownership (S5a): a tie is refused, a module without a file or below no directory has no
//! directory owner, and a deeper component keeps its own modules out of its parent's claim.

use archkeel_contract::testing::{authorized, tree};
use archkeel_contract::Component;

use super::*;
use crate::edges::tests::golden;
use crate::ids::Table;
use crate::{Graph, Model, Settings};

/// The components of the shop tree, in contract order: root, domain, data, presentation.
fn components() -> Vec<Component> {
    let contract = tree(&authorized())
        .expect("the shop tree")
        .comparison()
        .clone();
    Model::components_of(&contract)
        .map(|table| table.iter().map(|(_, row)| row.clone()).collect())
        .unwrap_or_default()
}

fn graph() -> Graph {
    let reply = golden().expect("the golden reply");
    Graph::recorded(&reply.facts, Settings::default()).expect("the graph")
}

fn table(rows: Vec<Component>) -> Table<ComponentId, Component> {
    Table::of_rows(rows).expect("a table")
}

/// A claimless component at a directory.
fn at(component: &Component, directory: &str) -> Component {
    component.claiming(&[]).in_directory(directory)
}

#[test]
fn selection_respects_segment_boundaries() {
    use super::ModuleSelection::{Exact, Prefix};
    assert!(Exact("shop.app").matches("shop.app"));
    assert!(!Exact("shop.app").matches("shop.app.api"));
    assert!(Prefix("shop.app").matches("shop.app.api"));
    assert!(!Prefix("shop.app").matches("shop.apple"));
}

#[test]
fn a_tie_between_two_components_on_one_directory_is_refused_not_resolved_by_order() {
    let rows = components();
    let graph = graph();
    for order in [[0, 1], [1, 0]] {
        let tied = table(vec![at(&rows[order[0]], "src"), at(&rows[order[1]], "src")]);
        let result = with_directory_claims(tied, graph.modules().iter().map(|(_, row)| row));
        assert_eq!(result.err().as_deref(), Some("src"), "order {order:?}");
    }
}

#[test]
fn a_module_without_a_file_has_no_directory_owner() {
    let rows = components();
    let reply = golden().expect("the golden reply");
    let mut facts = reply.facts.clone();
    facts.files[0].rel_path.clear();
    let graph = Graph::recorded(&facts, Settings::default()).expect("the graph");
    let claimed = with_directory_claims(
        table(vec![at(&rows[0], "")]),
        graph.modules().iter().map(|(_, row)| row),
    )
    .expect("no tie");
    let (_, missing) = graph
        .modules()
        .iter()
        .find(|(_, row)| row.file().is_empty())
        .expect("a module without a file");
    assert_eq!(
        owner_of_table(&claimed, missing.name()),
        None,
        "the root does not claim a module that has no file"
    );
}

#[test]
fn a_deeper_component_with_its_own_claim_keeps_its_directory_out_of_the_parent() {
    let rows = components();
    let graph = graph();
    let parent = at(&rows[0], "");
    let child = at(&rows[1], "src/domain").claiming(&["shop.src.domain.order_x2e_ts".to_owned()]);
    let claimed = with_directory_claims(
        table(vec![parent, child]),
        graph.modules().iter().map(|(_, row)| row),
    )
    .expect("no tie");
    let owner = |name: &str| {
        owner_of_table(&claimed, name)
            .and_then(|id| claimed.get(id))
            .map(|row| row.path().clone())
    };
    // The child owns the module that its claim names.
    assert_eq!(
        owner("shop.src.domain.order_x2e_ts"),
        Some(Some("src/domain".to_owned()))
    );
    // The other modules below the child's directory have no owner: the parent does not take them.
    assert_eq!(owner("shop.src.domain.repository_x2e_ts"), None);
    // A module outside the child's directory belongs to the parent.
    assert_eq!(owner("shop.src.main_x2e_ts"), Some(Some(String::new())));
}
