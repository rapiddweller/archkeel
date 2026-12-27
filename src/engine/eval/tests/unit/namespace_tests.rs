// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A component that names a module outside the namespaces of ALL parts is flagged in a joined system exactly as in
//! one part. The namespace of the joined system is a SET: an empty namespace would hide the finding.

use archkeel_model::{Cause, Reason, Settings};
use serde_json::json;

use crate::proof::outside_namespace;
use crate::standard_libraries::StandardLibraries;
use crate::tests::{contract, shop_settings};

fn flagged(package: &str, namespaces: Option<Vec<&str>>) -> Vec<Reason> {
    let contract = contract(|value| {
        value[2].1["modules"] = json!([package]);
    })
    .expect("the contract loads");
    let settings = match namespaces {
        Some(set) => shop_settings().with_namespaces(set.into_iter().map(str::to_owned).collect()),
        None => shop_settings(),
    };
    outside_namespace(&contract, &settings, &StandardLibraries::single(&settings)).modules
}

#[test]
fn a_package_outside_every_namespace_is_flagged_in_one_part_and_in_a_joined_system() {
    let expected = [Reason::from(Cause::OutsideNamespace("other.thing".into()))];
    assert_eq!(flagged("other.thing", None), expected);
    assert_eq!(flagged("other.thing", Some(vec!["shop", "lib"])), expected);
}

#[test]
fn a_package_of_another_part_is_foreign_alone_and_inside_when_joined() {
    assert_eq!(
        flagged("lib.thing", None),
        [Reason::from(Cause::OutsideNamespace("lib.thing".into()))]
    );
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
    let mut root = node("root");
    root["types"] = json!([{"name":"PythonRandom","kind":"opaque","binding":"random:Random"}]);
    let mut consumer = node("consumer");
    consumer["requires"] = json!([{
        "component":"root", "rationale":"Use the declared type.",
        "through":[], "uses":[{"type":"PythonRandom","members":[]}]
    }]);
    let built = tree(&[("", root.clone()), ("consumer", consumer.clone())]).unwrap();
    let settings = Settings::new(
        "shop".into(),
        Some(archkeel_facts::envelope::Profile::Python.analysis_capabilities()),
        vec!["random".into()],
    );
    let standard = outside_namespace(
        built.comparison(),
        &settings,
        &StandardLibraries::single(&settings),
    );
    assert!(standard.modules.is_empty() && standard.bindings.is_empty());
    let unknown = Settings::new(
        "shop".into(),
        Some(archkeel_facts::envelope::Profile::Python.analysis_capabilities()),
        vec![],
    );
    let random = Reason::from(Cause::OutsideNamespace("random".into()));
    let foreign = outside_namespace(
        built.comparison(),
        &unknown,
        &StandardLibraries::single(&unknown),
    );
    assert!(foreign.modules.is_empty());
    assert_eq!(foreign.bindings, vec![random.clone(); 2]);
    root["provides"] = json!([{
        "id":"api", "operations":[{"name":"create","binding":"random:Random"}]
    }]);
    let operation = tree(&[("", root.clone()), ("consumer", consumer.clone())]).unwrap();
    assert_eq!(
        outside_namespace(
            operation.comparison(),
            &settings,
            &StandardLibraries::single(&settings)
        )
        .modules,
        std::slice::from_ref(&random)
    );
    consumer["requires"][0]["through"] = json!(["api.create"]);
    let granted = tree(&[("", root.clone()), ("consumer", consumer.clone())]).unwrap();
    assert_eq!(
        outside_namespace(
            granted.comparison(),
            &settings,
            &StandardLibraries::single(&settings)
        )
        .modules,
        vec![random.clone(); 2]
    );
    root["modules"] = json!(["random"]);
    let claimed = tree(&[("", root), ("consumer", consumer)]).unwrap();
    let foreign = outside_namespace(
        claimed.comparison(),
        &unknown,
        &StandardLibraries::single(&unknown),
    );
    assert_eq!(foreign.bindings, vec![random.clone(); 2]);
    assert_eq!(foreign.modules, vec![random.clone(); 3]);
    assert_eq!(
        outside_namespace(
            claimed.comparison(),
            &settings,
            &StandardLibraries::single(&settings)
        )
        .modules,
        foreign.modules
    );
}
