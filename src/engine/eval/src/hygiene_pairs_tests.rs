// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::reason::GapKind;
use serde_json::json;

use super::*;
use crate::gap_effects::tests::model;

fn forbid(id: &str, source: &str, target: &str) -> serde_json::Value {
    json!({"id": id, "kind": "forbidden_dependency", "source": source, "target": target,
           "include_type_checking": true, "allowed_sources": []})
}

fn found(rules: &[serde_json::Value]) -> Vec<String> {
    let contract = archkeel_contract::testing::architecture_fixture_contract(rules);
    let Ok(contract) = contract else {
        return vec!["no contract".to_owned()];
    };
    let Ok(model) = model(&contract) else {
        return vec!["no model".to_owned()];
    };
    closed_world(&model)
        .into_iter()
        .map(|(code, subject, _)| format!("{code} {subject}"))
        .collect()
}

#[test]
fn a_grant_that_a_forbidden_rule_forbids_is_a_contradiction_of_the_contract() {
    // The fixture grants `app -> store` and a rule `DEP-APP-NO-STORE-*` forbids the same pair. Each
    // side names the modules that one directory node claims, so the pair resolves by directory
    // ownership. A second rule for the pair makes it a duplicate.
    let code = GapKind::ClosedWorldObservedForbidden;
    let rows = found(&[]);
    assert!(rows.contains(&format!("{code} app -> store")), "{rows:?}");
    assert!(
        !rows
            .iter()
            .any(|row| row.starts_with("closed_world.duplicate")),
        "{rows:?}"
    );
    let mut second = forbid("TWO", "shop.app", "shop.store");
    second["effect"] = json!("warn");
    assert_eq!(found(&[second.clone()]), rows);
    second["effect"] = json!("enforce");
    let twice = found(&[second]);
    assert!(
        twice.contains(&format!("{} app -> store", GapKind::ClosedWorldDuplicate)),
        "{twice:?}"
    );
}

#[test]
fn a_selector_that_names_no_scanned_module_decides_no_pair() {
    let base = found(&[]);
    assert_eq!(found(&[forbid("NONE", "shop.nothing", "shop.store")]), base);
}

#[test]
fn a_pair_without_a_grant_is_no_contradiction() {
    // `render -> store` is forbidden by the fixture and granted by nobody.
    let rows = found(&[forbid("RENDER-NO-STORE", "shop.render", "shop.store")]);
    assert!(
        !rows.iter().any(|row| row.ends_with("render -> store")),
        "{rows:?}"
    );
}
