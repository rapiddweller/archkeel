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
fn duplicate_explicit_claims_fail_even_without_file_evidence() {
    // Assemble separately so tree validation cannot catch the conflict first.
    let rows = ["base", "other"].map(|id| {
        let mut node = archkeel_contract::testing::node(id);
        node["owns"] = serde_json::json!(["errors/base.py"]);
        let contract = tree(&[("", node)]).unwrap();
        contract.comparison().components()[0].in_directory(id)
    });
    let result = with_directory_claims(table(rows.into()), std::iter::empty());
    assert_eq!(result.err().as_deref(), Some("errors/base.py"));
}

#[test]
fn python_file_claims_use_collected_names_and_respect_path_segments() {
    use archkeel_contract::testing::node;
    use archkeel_facts::ids::ModuleName;
    use serde_json::json;

    let mut root = node("root");
    root["owns"] = json!([]);
    let mut base = node("base");
    base["owns"] = json!(["errors/base/base.py"]);
    let mut codes = node("codes");
    codes["owns"] = json!(["errors/codes/codes.py"]);
    let mut clients = node("clients");
    clients["owns"] = json!(["io/clients", "io/source_scope.py"]);
    let contract = tree(&[
        ("", root),
        ("errors/base", base),
        ("errors/codes", codes),
        ("io", clients),
    ])
    .unwrap();
    let template = &golden().unwrap().facts.files[0];
    let cases = [
        ("errors/base/base.py", "ce.errors.base", Some("base")),
        ("errors/codes/codes.py", "ce.errors.codes", Some("codes")),
        ("errors/other.py", "ce.errors.other", None),
        ("io/clients/__init__.py", "ce.io.clients", Some("clients")),
        (
            "io/clients/db/sql.py",
            "ce.io.clients.db.sql",
            Some("clients"),
        ),
        ("io/source_scope.py", "ce.io.source_scope", Some("clients")),
        ("io/clients_extra/db.py", "ce.io.clients_extra.db", None),
    ];
    let files = cases.map(|(path, name, _)| {
        let mut file = template.clone();
        file.rel_path = path.to_owned();
        file.module = ModuleName::new(name);
        file
    });
    let (modules, _) = crate::modules::tables(&files).unwrap();
    let claimed = with_directory_claims(
        Model::components_of(contract.comparison()).unwrap(),
        modules.iter().map(|(_, module)| module),
    )
    .unwrap();
    for (path, name, expected) in cases {
        let owner = owner_of_table(&claimed, name).and_then(|id| claimed.get(id));
        assert_eq!(owner.map(Component::display_name), expected, "{path}");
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
