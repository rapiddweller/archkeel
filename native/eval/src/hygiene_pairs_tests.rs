// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use serde_json::json;

use super::*;

#[test]
fn whole_package_rules_decide_pairs_and_name_the_closed_world_defects() {
    let forbid = |id, source, target| {
        json!({
            "id": id, "kind": "forbidden_dependency", "source": source, "target": target,
            "include_type_checking": true, "allowed_sources": [],
            "rationale": "Keep the layers apart.", "provenance": ["d.md"], "decided_by": "architect",
        })
    };
    // Two directories `a` and `b` below the root node, which holds the rules; `a` requires `b`.
    let contract_of = |rules: serde_json::Value| {
        let mut root = archkeel_contract::testing::node("shop");
        root["rules"] = rules;
        let mut a = archkeel_contract::testing::node("a");
        a["requires"] = json!([{"component": "b", "rationale": "Load the orders.", "through": []}]);
        let b = archkeel_contract::testing::node("b");
        archkeel_contract::testing::tree(&[("", root), ("a", a), ("b", b)])
            .map(|tree| tree.flat_contract())
    };
    let rules = json!([
        forbid("F1", "shop.b", "shop.a"),
        forbid("F2", "shop.b", "shop.a"),
        forbid("PART", "shop.a.x", "shop.b")
    ]);
    let observed = [("b".to_owned(), "a".to_owned())].into();
    let Ok(contract) = contract_of(rules) else {
        return assert_eq!("complete contract", "");
    };
    let (open, found) = closed_world(&contract, &observed);
    // The root node `shop` is a component in v6, so its pairs with `a` and `b` are open too. A whole-package rule
    // decides no pair: a v6 component holds no package (`selection::dependency_pair` needs one), so the pair
    // `b -> a` that the flat test decided stays open, and no closed-world finding can follow from a rule.
    assert_eq!(
        open.as_deref(),
        Some(concat!(
            "6 open dependency decisions: Component dependency directions remain undecided. ",
            "a -> b, a -> shop, b -> a, b -> shop, shop -> a, shop -> b"
        ))
    );
    assert!(found.is_empty(), "{found:?}");

    let complete = json!([{
        "id": "R", "kind": "complete_requires", "rationale": "Declare every dependency.",
        "provenance": ["d.md"], "decided_by": "architect",
    }]);
    let Ok(contract) = contract_of(complete) else {
        return assert_eq!("complete contract", "");
    };
    let (open, found) = closed_world(&contract, &BTreeSet::new());
    assert!(open.is_none() && found.is_empty());
}
