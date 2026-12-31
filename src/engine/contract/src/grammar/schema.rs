// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The schema of the marker-6 node, generated from the Rust grammar types of `node.rs`. The rule and
//! declaration definitions are the ones that the contract crate already generates for its own node
//! (`node_schema.rs`): they are taken as generated, not copied. The semantic rules cannot be stated
//! in JSON Schema; their text travels in `x-semantic`.

use schemars::generate::SchemaSettings;
use serde_json::{json, Map, Value};

use crate::grammar::node::{ChildNode, RootNode};
use crate::grammar::parse::LayoutFile;
use crate::node_schema::RuleGrammar;

/// The semantic rules of the grammar (frozen text). Two numbers are retired and keep their place.
pub(crate) const SEMANTIC: [&str; 21] = [
    "SM21 Explicit ownership paths must be disjoint. They can narrow an implicit directory but cannot contain one.",
    "SM22 A child contract can own only its own folder or paths below it. The root contract can own any repository-relative path.",
    "SM1 names are unique: component ids in the tree; interface ids, type names and constant names in one component; operation names in one interface; parameter names in one signature; field names in one record.",
    "SM2 requires.component and required_interfaces.provider name a declared component; no self-require; one grant for each provider.",
    "SM3 Each requires.through entry names a provider interface or an interface.operation. A whole interface selects its active operations with explicit bindings and its declared member uses. Selectors must not overlap. requires.constants names only active provider constants with explicit bindings.",
    "SM4 (retired) the need list is removed: it restated the provider. ALLOWED access is the grant; a REQUIRED use is the grant's `obligation`; observed use is a fact, derived by the reader, and is neither.",
    "SM5 (retired) see SM4.",
    "SM6 An external type names a reference (module:Name). It grants no local binding or member. Every type name is a builtin or resolves to a declared type: `Name` in this component, `component.Name` in another.",
    "SM7 `errors` is allowed only when `returns` is not a `result`.",
    "SM8 a signature that names a type of another component needs a grant to that component. A grant covers the provider's authorized types; `through` narrows operations only.",
    "SM9 a layout position names a declared component.",
    "SM10 A binding without a signature identifies an operation but makes no signature commitment. Eval checks active declared signatures. An explicit signature_conformity rule without a measurable subject cannot pass.",
    "SM13 an explicit binding names an item (`module.path:Name`), never a module path; no two declarations of one tree share a binding. (Structural part: ItemBinding.)",
    "SM14 CORE ONLY, needs collected facts, not run by the reference model: without a binding the derived binding must be unique (Rust: one Cargo package in the directory, the name unique in the crate root); a binding equal to the derived one is refused (SPOT); every binding and every module port names a public item or module that the collector sees.",
    "SM15 Each uses entry names a provider type once and lists declared members or selects its record projection. A projection grants public fields only. Its record and listed transport types need active, unique local bindings. A record with open_fields: true requires fields, forbids projection, and refuses projection: true grants; its declared fields are checked as a selected subset and extra public fields are allowed. Grant types transport active, uniquely bound local types and their referenced types without members. Interface uses name active, explicitly bound local types and active, unambiguous members. An interface with no operations needs a member or projection. Grants with types, projections or whole-interface uses cannot repeat a type use or overlap an operation binding. An alias requires an explicit uses entry with an empty members list. Its target is not granted.",
    "SM16 a grant lists only module ports that the provider declares. A port is open only when the grant lists it in `modules`; there is no default. An observed import of a closed port is a violation measured by Eval (S6).",
    "SM17 a planned component (`lifecycle: planned`) declares only planned items and no module port (component.rs:57-65). One declaration carries one lifecycle state; there is no second list.",
    "SM18 an `obligation: required` grant must reach something: an operation in `through`, a listed port or a provider type.",
    "SM19 (coverage note) a type with `lifecycle: planned` that no declaration references is a proposed declaration that is not applied; the reader reports it as a GAP.",
    "SM12 a component `layer` appears in the `layers` of a `layer_order` rule when the tree has one.",
    "SM11 a declared type name is not a builtin name (bool integer number text bytes unit).",
];

/// The mark of each property: whether it exists today, is new, or was removed.
const TAGS: [(&str, &str); 18] = [
    ("contract_mode", "today"),
    ("owns", "today"),
    ("schema", "today"),
    ("id", "today"),
    ("responsibilities", "today"),
    ("forbidden_responsibilities", "today"),
    ("layer", "today"),
    ("scan", "today"),
    ("requires", "today"),
    ("rules", "today"),
    ("declarations", "today"),
    ("decided_by", "today"),
    ("lifecycle", "today"),
    ("constants", "proposal"),
    ("modules", "proposal"),
    ("provides", "proposal"),
    ("types", "proposal"),
    ("required_interfaces", "removed"),
];

fn root_schema<T: schemars::JsonSchema>() -> Option<Value> {
    let generator = SchemaSettings::draft2020_12().into_generator();
    serde_json::to_value(generator.into_root_schema_for::<T>()).ok()
}

/// The property of the existing node schema, without the `null` alternative.
fn existing_property(existing: &Value, key: &str) -> Option<Value> {
    let property = existing.get("properties")?.get(key)?.clone();
    if let Some(options) = property.get("anyOf").and_then(Value::as_array) {
        return options
            .iter()
            .find(|option| **option != json!({"type": "null"}))
            .cloned();
    }
    let mut property = property;
    if let Some(types) = property.get("type").and_then(Value::as_array).cloned() {
        let kept = types.into_iter().find(|name| name != "null")?;
        property.as_object_mut()?.insert("type".into(), kept);
    }
    Some(property)
}

/// The schema of the marker-6 grammar: entry points `RootNode`, `ChildNode` and `LayoutFile`.
pub(crate) fn grammar_schema() -> Option<Value> {
    let existing = root_schema::<RuleGrammar>()?;
    let mut defs = Map::new();
    let mut entries = Vec::new();
    for (name, mut top) in [
        ("ChildNode", root_schema::<ChildNode>()?),
        ("RootNode", root_schema::<RootNode>()?),
        ("LayoutFile", root_schema::<LayoutFile>()?),
    ] {
        let object = top.as_object_mut()?;
        if let Some(Value::Object(found)) = object.remove("$defs") {
            defs.extend(found);
        }
        object.remove("$schema");
        entries.push((name, top));
    }
    defs.remove("Rules");
    defs.remove("Declarations");
    for key in ["rules", "declarations"] {
        let property = existing_property(&existing, key)?;
        for (_, top) in &mut entries {
            if let Some(slot) = top.get_mut("properties").and_then(|p| p.get_mut(key)) {
                *slot = property.clone();
            }
        }
    }
    if let Some(Value::Object(found)) = existing.get("$defs") {
        defs.extend(found.clone());
    }
    for (_, top) in &mut entries {
        for (property, tag) in TAGS {
            if let Some(slot) = top.get_mut("properties").and_then(|p| p.get_mut(property)) {
                slot.as_object_mut()?.insert("x-tag".into(), json!(tag));
            }
        }
    }
    for (name, top) in entries {
        defs.insert(name.into(), top);
    }
    Some(json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "urn:archkeel:contract:contract-6.schema.json",
        "title": "ArchKeel 5.0 contract grammar input schema",
        "description": "Entry points are RootNode, ChildNode and LayoutFile. The file path selects the entry point. Semantic rules need checks beyond JSON Schema.",
        "x-generated": {"from": "src/engine/contract/src/grammar/schema.rs"},
        "$ref": "#/$defs/ChildNode",
        "$defs": defs,
        "x-semantic": SEMANTIC
    }))
}
