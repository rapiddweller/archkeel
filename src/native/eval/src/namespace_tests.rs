// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A component that names a module outside the namespaces of ALL parts is flagged in a joined system exactly as in
//! one part. The namespace of the joined system is a SET: an empty namespace would hide the finding.

use serde_json::json;

use crate::proof::outside_namespace;
use crate::tests::{contract, shop_settings};

fn flagged(package: &str, namespaces: Option<Vec<&str>>) -> Vec<String> {
    let contract = contract(|value| {
        value[2].1["modules"] = json!([package]);
    })
    .expect("the contract loads");
    let settings = match namespaces {
        Some(set) => shop_settings().with_namespaces(set.into_iter().map(str::to_owned).collect()),
        None => shop_settings(),
    };
    outside_namespace(&contract, &settings)
}

#[test]
fn a_package_outside_every_namespace_is_flagged_in_one_part_and_in_a_joined_system() {
    assert_eq!(flagged("other.thing", None), ["other.thing"]);
    assert_eq!(
        flagged("other.thing", Some(vec!["shop", "lib"])),
        ["other.thing"]
    );
}

#[test]
fn a_package_of_another_part_is_foreign_alone_and_inside_when_joined() {
    assert_eq!(flagged("lib.thing", None), ["lib.thing"]);
    assert!(flagged("lib.thing", Some(vec!["shop", "lib"])).is_empty());
}

/// Why the namespace is a set: with an empty namespace the same defect reads clean.
#[test]
fn an_empty_namespace_would_hide_the_finding() {
    assert!(flagged("other.thing", Some(vec![""])).is_empty());
}

#[test]
fn standard_type_bindings_do_not_claim_scope() {
    use archkeel_contract::testing::{node, tree};
    use archkeel_model::Settings;

    let mut root = node("root");
    root["types"] = json!([{"name":"PythonRandom","kind":"opaque","binding":"random:Random"}]);
    let mut consumer = node("consumer");
    consumer["requires"] = json!([{
        "component":"root", "rationale":"Use the declared type.",
        "through":[], "uses":[{"type":"PythonRandom","members":[]}]
    }]);
    let built = tree(&[("", root.clone()), ("consumer", consumer.clone())]).unwrap();
    let settings = Settings::new("shop".into(), "python".into(), vec!["random".into()]);
    assert!(outside_namespace(built.comparison(), &settings).is_empty());
    let unknown = Settings::new("shop".into(), "python".into(), vec![]);
    assert_eq!(
        outside_namespace(built.comparison(), &unknown),
        ["random", "random"]
    );
    root["provides"] = json!([{
        "id":"api", "operations":[{"name":"create","binding":"random:Random"}]
    }]);
    let operation = tree(&[("", root.clone()), ("consumer", consumer.clone())]).unwrap();
    assert_eq!(
        outside_namespace(operation.comparison(), &settings),
        ["random"]
    );
    consumer["requires"][0]["through"] = json!(["api.create"]);
    let granted = tree(&[("", root.clone()), ("consumer", consumer.clone())]).unwrap();
    assert_eq!(
        outside_namespace(granted.comparison(), &settings),
        ["random", "random"]
    );
    root["modules"] = json!(["random"]);
    let claimed = tree(&[("", root), ("consumer", consumer)]).unwrap();
    assert_eq!(
        outside_namespace(claimed.comparison(), &settings),
        ["random", "random", "random"]
    );
}
