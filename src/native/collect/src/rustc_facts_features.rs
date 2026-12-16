// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Cargo owns feature activation. Check its effective features on each workspace artifact.

use super::{BTreeMap, BTreeSet, Members, Unavailable, Value};

// Host builds do not activate dependencies for other target platforms.
pub(super) fn check_dependencies(meta: &Value, members: &Members) -> Result<(), Unavailable> {
    let packages = meta["packages"]
        .as_array()
        .ok_or(Unavailable::MetadataFailed)?;
    let mut scoped = BTreeMap::new();
    for package in packages {
        let id = package["id"].as_str().ok_or(Unavailable::MetadataFailed)?;
        if let Some((_, tests)) = members.test_features.get(id) {
            let name = package["name"]
                .as_str()
                .ok_or(Unavailable::MetadataFailed)?;
            scoped.insert(name, tests);
        }
    }
    for package in packages {
        let deps = package["dependencies"]
            .as_array()
            .ok_or(Unavailable::MetadataFailed)?;
        for dep in deps.iter().filter(|d| d["kind"] != "dev") {
            let name = dep["name"].as_str().ok_or(Unavailable::MetadataFailed)?;
            let Some(tests) = scoped.get(name) else {
                continue;
            };
            let alias = dep["rename"].as_str().unwrap_or(name);
            if !disjoint(&dep["features"], tests) || forwards(package, alias, tests, members)? {
                return Err(Unavailable::MetadataFailed);
            }
        }
    }
    Ok(())
}

fn forwards(
    package: &Value,
    alias: &str,
    tests: &BTreeSet<String>,
    members: &Members,
) -> Result<bool, Unavailable> {
    let own = members
        .test_features
        .get(package["id"].as_str().ok_or(Unavailable::MetadataFailed)?);
    for (name, values) in package["features"]
        .as_object()
        .ok_or(Unavailable::MetadataFailed)?
    {
        if own.is_some_and(|(_, excluded)| excluded.contains(name)) {
            continue;
        }
        for value in values.as_array().ok_or(Unavailable::MetadataFailed)? {
            let entry = value.as_str().ok_or(Unavailable::MetadataFailed)?;
            if entry.split_once('/').is_some_and(|(key, feature)| {
                key.trim_end_matches('?') == alias && tests.contains(feature)
            }) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

pub(super) fn declared(package: &Value) -> Result<BTreeSet<String>, Unavailable> {
    let Some(value) = package.pointer("/metadata/archkeel/test-features") else {
        return Ok(BTreeSet::new());
    };
    let names = value.as_array().ok_or(Unavailable::MetadataFailed)?;
    let features = package["features"]
        .as_object()
        .ok_or(Unavailable::MetadataFailed)?;
    let mut tests = BTreeSet::new();
    for item in names {
        let name = item.as_str().ok_or(Unavailable::MetadataFailed)?;
        if name == "default" || !features.contains_key(name) || !tests.insert(name.to_owned()) {
            return Err(Unavailable::MetadataFailed);
        }
    }
    // Cargo skips a binary with unmet required features. Its absence cannot prove test scope.
    for target in package["targets"]
        .as_array()
        .ok_or(Unavailable::MetadataFailed)?
    {
        if matches!(
            target["kind"][0].as_str(),
            Some("test" | "example" | "bench")
        ) {
            continue;
        }
        if let Some(required) = target.get("required-features") {
            if !disjoint(required, &tests) {
                return Err(Unavailable::MetadataFailed);
            }
        }
    }
    Ok(tests)
}

fn disjoint(features: &Value, tests: &BTreeSet<String>) -> bool {
    features.as_array().is_some_and(|items| {
        items
            .iter()
            .all(|feature| feature.as_str().is_some_and(|name| !tests.contains(name)))
    })
}

fn script_preserves_features(row: &Value) -> Option<()> {
    for cfg in row.get("cfgs")?.as_array()? {
        if cfg.as_str()?.split('=').next()?.trim() == "feature" {
            return None;
        }
    }
    Some(())
}

impl Members {
    pub(crate) fn requires_feature_proof(&self) -> bool {
        !self.test_features.is_empty()
    }

    /// `None` rejects incomplete evidence. `Some(false)` skips a non-member or a progress message.
    pub(crate) fn workspace_artifact(&self, row: &Value) -> Option<bool> {
        let reason = row.get("reason")?.as_str()?;
        if !matches!(reason, "compiler-artifact" | "build-script-executed") {
            return Some(false);
        }
        let scope = if self.test_features.is_empty() {
            None
        } else {
            self.test_features.get(row.get("package_id")?.as_str()?)
        };
        if reason == "build-script-executed" {
            // A script can inject a feature without changing Cargo's feature list.
            if scope.is_some() {
                script_preserves_features(row)?;
            }
            return Some(false);
        }
        let manifest = row.get("manifest_path")?.as_str()?;
        if scope.is_some_and(|(path, tests)| manifest != path || !disjoint(&row["features"], tests))
        {
            return None;
        }
        Some(self.manifests.contains(manifest))
    }
}

#[cfg(test)]
mod tests {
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
        assert!(check_dependencies(&meta, &members).is_ok());
        meta["packages"][1]["dependencies"][0]["kind"] = json!("build");
        assert!(check_dependencies(&meta, &members).is_err());
        meta["packages"][1]["dependencies"][0]["kind"] = Value::Null;
        meta["packages"][1]["dependencies"][0]["features"] = json!([]);
        meta["packages"][1]["features"] = json!({"product":["dep?/fixture"]});
        assert!(check_dependencies(&meta, &members).is_err());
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
        let mut message = json!({"reason":"build-script-executed","package_id":"a","cfgs":["feature=\"fixture\""]});
        assert_eq!(members.workspace_artifact(&message), None);
        message["cfgs"] = json!(["platform"]);
        assert_eq!(members.workspace_artifact(&message), Some(false));
    }
}
