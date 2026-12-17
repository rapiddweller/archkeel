// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::super::Members;
use super::*;
use serde_json::json;

#[test]
fn target_specific_builds_and_renamed_forwarding_can_activate_a_test_feature() {
    let mut members = Members::default();
    members.test_features.insert(
        "a".into(),
        ("a/Cargo.toml".into(), BTreeSet::from(["fixture".into()])),
    );
    let mut meta = json!({"packages":[
        {"id":"a","name":"lib","dependencies":[]},
        {"id":"b","features":{},"dependencies":[{"name":"lib","rename":"dep","kind":"dev","target":"cfg(windows)","features":["fixture"]}]}
    ]});
    assert!(check_dependencies(&meta, &members.test_features).is_ok());
    meta["packages"][1]["dependencies"][0]["kind"] = json!("build");
    assert!(check_dependencies(&meta, &members.test_features).is_err());
    meta["packages"][1]["dependencies"][0]["kind"] = Value::Null;
    meta["packages"][1]["dependencies"][0]["features"] = json!([]);
    meta["packages"][1]["features"] = json!({"product":["dep?/fixture"]});
    assert!(check_dependencies(&meta, &members.test_features).is_err());
}

#[test]
fn a_production_binary_cannot_disappear_behind_a_required_test_feature() {
    let mut package = json!({
        "metadata":{"archkeel":{"test-features":["fixture"]}},
        "features":{"fixture":[]},
        "targets":[{"kind":["bin"],"required-features":["fixture"]}]
    });
    assert!(declared(&package).is_err());
    package["targets"][0]["kind"] = json!(["test"]);
    assert_eq!(
        declared(&package).map_err(|why| why.describe()).unwrap(),
        BTreeSet::from(["fixture".into()])
    );
    package["features"] = json!({});
    assert!(declared(&package).is_err());
}

#[test]
fn a_script_cannot_inject_a_test_feature_into_the_build() {
    let mut members = Members::default();
    members.test_features.insert(
        "a".into(),
        ("a/Cargo.toml".into(), BTreeSet::from(["fixture".into()])),
    );
    let mut message =
        json!({"reason":"build-script-executed","package_id":"a","cfgs":["feature=\"fixture\""]});
    assert_eq!(members.workspace_artifact(&message), None);
    message["cfgs"] = json!(["platform"]);
    assert_eq!(members.workspace_artifact(&message), Some(false));
}
