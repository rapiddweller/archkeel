// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Component ownership lookup for canonical findings in Base stores.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

pub(super) fn ownership_maps(
    topology: Option<&Map<String, Value>>,
) -> (
    BTreeSet<String>,
    BTreeMap<String, String>,
    BTreeMap<String, String>,
) {
    let mut comp_ids = BTreeSet::new();
    let mut mod_owner = BTreeMap::new();
    let mut path_owner = BTreeMap::new();
    let Some(topo) = topology else {
        return (comp_ids, mod_owner, path_owner);
    };
    for id in topo
        .get("components")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|c| c.get("id")?.as_str())
    {
        comp_ids.insert(id.to_owned());
    }
    for m in topo
        .get("modules")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
    {
        let Some(comp) = m.get("component").and_then(Value::as_str) else {
            continue;
        };
        if let Some(name) = m.get("name").and_then(Value::as_str) {
            mod_owner.insert(name.to_owned(), comp.to_owned());
        }
        if let Some(path) = m.get("path").and_then(Value::as_str) {
            path_owner.insert(path.to_owned(), comp.to_owned());
        }
    }
    (comp_ids, mod_owner, path_owner)
}

fn owner_of(
    val: Option<&Value>,
    comp_ids: &BTreeSet<String>,
    mod_owner: &BTreeMap<String, String>,
    path_owner: &BTreeMap<String, String>,
) -> Option<String> {
    let name = val.and_then(Value::as_str).filter(|s| !s.is_empty())?;
    if comp_ids.contains(name) {
        return Some(name.to_owned());
    }
    mod_owner
        .get(name)
        .or_else(|| path_owner.get(name))
        .cloned()
}

pub(super) fn finding_components(
    c: &Map<String, Value>,
    comp_ids: &BTreeSet<String>,
    mod_owner: &BTreeMap<String, String>,
    path_owner: &BTreeMap<String, String>,
) -> Vec<String> {
    let mut found = BTreeSet::new();
    for key in ["source_component", "target_component", "component"] {
        if let Some(v) = c.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()) {
            found.insert(v.to_owned());
        }
    }
    collect_path_components(c, comp_ids, mod_owner, path_owner, &mut found);
    for m in c
        .get("members")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(o) = owner_of(Some(m), comp_ids, mod_owner, path_owner) {
            found.insert(o);
        }
    }
    if c.get("source_component").is_none_or(Value::is_null) {
        if let Some(o) = owner_of(c.get("source"), comp_ids, mod_owner, path_owner) {
            found.insert(o);
        }
        if c.get("target_component").is_none_or(Value::is_null) {
            add_location_owners(c.get("locations"), path_owner, &mut found);
        }
    }
    found.into_iter().collect()
}

fn collect_path_components(
    c: &Map<String, Value>,
    comp_ids: &BTreeSet<String>,
    mod_owner: &BTreeMap<String, String>,
    path_owner: &BTreeMap<String, String>,
    found: &mut BTreeSet<String>,
) {
    let steps = c
        .get("path")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    for step in steps.filter_map(Value::as_object) {
        for k in ["source_component", "target_component"] {
            if let Some(v) = step
                .get(k)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                found.insert(v.to_owned());
            }
        }
        for k in ["from", "to", "source", "target"] {
            if let Some(o) = owner_of(step.get(k), comp_ids, mod_owner, path_owner) {
                found.insert(o);
            }
        }
        add_location_owners(step.get("locations"), path_owner, found);
    }
}

fn add_location_owners(
    locations: Option<&Value>,
    path_owner: &BTreeMap<String, String>,
    found: &mut BTreeSet<String>,
) {
    for p in locations
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|l| l.get("path")?.as_str())
    {
        if let Some(o) = path_owner.get(p) {
            found.insert(o.clone());
        }
    }
}
