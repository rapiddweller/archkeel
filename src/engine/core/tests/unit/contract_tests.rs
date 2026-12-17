// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The contract tree of the `Contract` request: a refused tree is a named state, no partial tree is ever used,
//! and a UML target carries its comparison need (AD-3405). The hostile shapes of a tree (path escape, depth,
//! file count, duplicate id, unreadable directory, a node of another marker) are refused by the reader of the
//! contract crate (`policy::directory_tree_tests`, `policy::directory_tree_semantic_tests`).

use serde_json::{json, Value};

use archkeel_model::{Input, Reason, UmlGap, UmlTarget};

use crate::engine::tests::{nodes_of, Nodes};
use crate::engine::Engine;
use crate::request::Request;
use crate::rules::CoreInputs;

use super::{load, ContractState, Usable};

const ROOT: &str = ".archkeel.json";

fn assignment(id: &str, source: &str) -> Value {
    json!({"id": id, "kind": "complete_assignment", "source": source,
           "rationale": "Each module has an owner.", "provenance": ["d.md"],
           "decided_by": "architect"})
}

/// A tree of one root node with the `rules` and the `declarations`.
fn tree(rules: Vec<Value>, declarations: Option<Value>) -> Nodes {
    let mut root = archkeel_contract::testing::node("shop");
    root["rules"] = json!(rules);
    if let Some(declarations) = declarations {
        root["declarations"] = declarations;
    }
    nodes_of(&[("", root)])
}

/// The state of the nodes, and the contract when the core can use it.
fn answer(nodes: Nodes) -> (ContractState, Option<Usable>) {
    match load(nodes) {
        Ok(usable) => (usable.state(), Some(usable)),
        Err(state) => (state, None),
    }
}

#[test]
fn an_empty_uml_target_names_the_target_of_the_tree() {
    let empty = json!({"uml": {"schema_version": "1.1.0"}});
    let (state, usable) = answer(tree(vec![], Some(empty)));
    assert!(matches!(state, ContractState::Parsed(_)), "{state:?}");
    let row = super::uml_row(usable.as_ref(), ROOT);
    assert_eq!(
        row,
        Some((
            "UML-TARGET-c8154f2f7ddaf14c".to_owned(),
            UmlTarget::Gap(UmlGap::Empty)
        ))
    );
    let (_, plain) = answer(tree(vec![], None));
    assert!(super::uml_row(plain.as_ref(), ROOT).is_none());
}

#[test]
fn the_rules_of_a_tree_without_a_reply_name_the_missing_reply_for_each_rule() {
    let mut engine = Engine::default();
    let _ = engine.answer(Request::Contract(tree(vec![assignment("R", "shop")], None)));
    let (frame, reasons) = crate::engine::tests::ruled(&mut engine, CoreInputs::default());
    let missing = Reason::MissingInput(Input::Reply).to_string();
    assert_eq!(reasons.get("R"), Some(&missing));
    assert_eq!(frame["rules"], json!({}));
}

#[test]
fn a_refused_contract_after_a_good_tree_leaves_no_contract_in_the_engine() {
    let good = tree(vec![assignment("R", "shop")], None);
    let mut engine = Engine::default();
    let _ = engine.answer(Request::Contract(good.clone()));
    assert!(engine.usable().is_some());
    // A root node that is no JSON.
    let mut broken = good.clone();
    broken.insert(ROOT.to_owned(), b"{".to_vec());
    let _ = engine.answer(Request::Contract(broken));
    assert!(engine.usable().is_none());
    let _ = engine.answer(Request::Contract(good.clone()));
    assert!(engine.usable().is_some());
    // A tree without its root node replaces the old one.
    let mut headless = good;
    headless.remove(ROOT);
    let _ = engine.answer(Request::Contract(headless));
    assert!(
        engine.usable().is_none(),
        "a tree without its root replaces the old one"
    );
}

/// A root with one planned module entity in its UML target: the language of the entity is not claimed.
fn root_with_uml_target() -> Nodes {
    let uml = json!({"uml": {"schema_version": "1.1.0", "entities": [
        {"id": "m", "kind": "module", "qualified_name": "a.b", "language": "python",
         "presence": "planned", "provenance": ["docs/target.md"], "responsibilities": ["x"]}]}});
    tree(vec![], Some(uml))
}

/// AD-494: the UML row of a root target carries the target that the model compares.
#[test]
fn a_root_uml_target_row_carries_its_target_for_the_comparison() {
    let (state, usable) = answer(root_with_uml_target());
    assert!(matches!(state, ContractState::Parsed(_)), "{state:?}");
    let row = super::uml_row(usable.as_ref(), ROOT);
    let counts = row.as_ref().and_then(|(_, target)| match target {
        UmlTarget::Compare(found) => Some(found.counts()),
        UmlTarget::Gap(_) => None,
    });
    assert_eq!(counts, Some((1, 0, 0)));
    // Control: a contract with no UML target has no row to compare, so the count above comes from the target.
    let (_, plain) = answer(tree(vec![], None));
    assert!(super::uml_row(plain.as_ref(), ROOT).is_none());
}

/// AD-512: only a UML target that the core compares gives a need. A contract without a target gives none, so its
/// run reads no symbols.
#[test]
fn only_a_compared_uml_target_gives_the_need_for_symbols() {
    let (_, compared) = answer(root_with_uml_target());
    let needs = compared.as_ref().map(super::Usable::needs);
    assert_eq!(needs.map(|needs| needs.symbols()), Some(true));
    let (_, plain) = answer(tree(vec![], None));
    assert_eq!(
        plain.as_ref().map(|usable| usable.needs().symbols()),
        Some(false)
    );
}

#[test]
fn complete_requires_with_active_opaque_type_needs_symbols_without_uml() {
    let requires_rule = json!({
        "id": "REQ",
        "kind": "complete_requires",
        "rationale": "All dependencies must be granted.",
        "provenance": ["docs/target.md"],
        "decided_by": "architect"
    });
    let mut root_active = archkeel_contract::testing::node("shop");
    root_active["rules"] = json!([requires_rule.clone()]);
    root_active["types"] = json!([{
        "kind": "opaque",
        "name": "Secret",
        "binding": "shop.core:Secret"
    }]);
    let (_, usable_active) = answer(nodes_of(&[("", root_active)]));
    assert_eq!(
        usable_active.as_ref().map(|u| u.needs().symbols()),
        Some(true)
    );

    let mut root_planned = archkeel_contract::testing::node("shop");
    root_planned["rules"] = json!([requires_rule]);
    root_planned["types"] = json!([{
        "kind": "opaque",
        "name": "Future",
        "lifecycle": "planned"
    }]);
    let (_, usable_planned) = answer(nodes_of(&[("", root_planned)]));
    assert_eq!(
        usable_planned.as_ref().map(|u| u.needs().symbols()),
        Some(false)
    );
}
