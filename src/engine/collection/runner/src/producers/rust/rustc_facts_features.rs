// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Cargo owns feature activation. Check its effective features on each workspace artifact.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::type_reach::Unavailable;
use serde_json::Value;

pub(super) type TestFeatures = BTreeMap<String, (String, BTreeSet<String>)>;

// Host builds do not activate dependencies for other target platforms.
pub(super) fn check_dependencies(meta: &Value, features: &TestFeatures) -> Result<(), Unavailable> {
    let packages = meta["packages"]
        .as_array()
        .ok_or(Unavailable::MetadataFailed)?;
    let mut scoped = BTreeMap::new();
    for package in packages {
        let id = package["id"].as_str().ok_or(Unavailable::MetadataFailed)?;
        if let Some((_, tests)) = features.get(id) {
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
            if !disjoint(&dep["features"], tests) || forwards(package, alias, tests, features)? {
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
    features: &TestFeatures,
) -> Result<bool, Unavailable> {
    let own = features.get(package["id"].as_str().ok_or(Unavailable::MetadataFailed)?);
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

pub(super) fn disjoint(features: &Value, tests: &BTreeSet<String>) -> bool {
    features.as_array().is_some_and(|items| {
        items
            .iter()
            .all(|feature| feature.as_str().is_some_and(|name| !tests.contains(name)))
    })
}

pub(super) fn script_preserves_features(row: &Value) -> Option<()> {
    for cfg in row.get("cfgs")?.as_array()? {
        if cfg.as_str()?.split('=').next()?.trim() == "feature" {
            return None;
        }
    }
    Some(())
}

#[cfg(test)]
#[path = "../../../tests/unit/rustc_facts_features_tests.rs"]
mod tests;
