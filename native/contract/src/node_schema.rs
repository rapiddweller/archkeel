// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The schema of the node document written by the contract serializer.

use std::borrow::Cow;
use std::collections::BTreeSet;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde_json::{json, Map, Value};

use crate::{rule_forms, Contract, Node, NODE_SCHEMA};

fn properties(value: &mut Value) -> Option<&mut Map<String, Value>> {
    value
        .as_object_mut()?
        .get_mut("properties")?
        .as_object_mut()
}

fn required(value: &mut Value, names: &[&str]) -> Option<()> {
    let map = value.as_object_mut()?;
    map.insert("required".into(), json!(names));
    map.insert("additionalProperties".into(), json!(false));
    Some(())
}

fn nullable(value: Value) -> Value {
    json!({"anyOf": [value, {"type": "null"}]})
}

fn prefix(value: &mut Value) {
    match value {
        Value::Object(map) => {
            if let Some(Value::String(reference)) = map.get_mut("$ref") {
                if let Some(name) = reference.strip_prefix("#/$defs/") {
                    *reference = format!("#/$defs/NodeDocument{name}");
                }
            }
            for value in map.values_mut() {
                prefix(value);
            }
        }
        Value::Array(values) => values.iter_mut().for_each(prefix),
        _ => {}
    }
}

fn references(value: &Value, found: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            if let Some(Value::String(reference)) = map.get("$ref") {
                if let Some(name) = reference.strip_prefix("#/$defs/NodeDocument") {
                    found.insert(name.to_owned());
                }
            }
            for value in map.values() {
                references(value, found);
            }
        }
        Value::Array(values) => values.iter().for_each(|value| references(value, found)),
        _ => {}
    }
}

fn document_rules(defs: &Map<String, Value>) -> Option<Value> {
    let rule = &defs["Rule"]["oneOf"];
    let head = defs.get("RuleHead")?.get("properties")?.as_object()?;
    let forms: Vec<_> = rule_forms().collect();
    let mut branches = Vec::new();
    for branch in rule.as_array()? {
        let kind = branch["properties"]["kind"]["const"].as_str()?;
        let form = forms
            .iter()
            .find(|form| serde_json::to_value(form.kind).ok().as_ref() == Some(&json!(kind)))?;
        let reference = branch["properties"]["value"]["$ref"].as_str()?;
        let name = reference.strip_prefix("#/$defs/")?;
        let mut fields = defs.get(name)?.get("properties")?.as_object()?.clone();
        if fields.remove("head").is_some() {
            fields.extend(head.clone());
        }
        fields.insert("kind".into(), json!({"const": kind, "type": "string"}));
        if kind == "no_component_cycles" {
            let level = fields.remove("level")?;
            fields.insert("level".into(), nullable(level));
        }
        let mut names: Vec<_> = form.required.iter().map(|name| json!(name)).collect();
        if !names.contains(&json!("kind")) {
            names.push(json!("kind"));
        }
        branches.push(json!({
            "type": "object", "properties": fields, "required": names,
            "additionalProperties": false
        }));
    }
    Some(json!({"oneOf": branches}))
}

fn document_definitions(defs: &mut Map<String, Value>) -> Option<()> {
    for schema in defs.values_mut() {
        let map = schema.as_object_mut()?;
        if map.contains_key("properties") {
            map.insert("additionalProperties".into(), json!(false));
        }
    }
    for (name, names) in [
        ("Declarations", &[][..]),
        ("Target", &["schema_version"][..]),
        ("Entity", &["id", "kind", "qualified_name", "language"][..]),
        ("Relationship", &["id", "kind", "source_id"][..]),
        (
            "TargetScope",
            &["scope_id", "mode", "rationale", "provenance"][..],
        ),
        ("Visibility", &[][..]),
        ("Signature", &[][..]),
        ("Parameter", &["name"][..]),
        (
            "TrojanHorseReach",
            &["id", "module", "rationale", "provenance"][..],
        ),
        ("ScanScope", &["language", "roots", "namespace"][..]),
    ] {
        required(defs.get_mut(name)?, names)?;
    }
    let declarations = properties(defs.get_mut("Declarations")?)?;
    let reach = declarations["trojan_horse_reach"].clone();
    declarations.insert("door_reach".into(), reach);
    for name in ["facade_budgets", "coupling_budgets"] {
        let field = declarations.get_mut(name)?;
        if let Some(Value::Array(types)) = field.as_object_mut()?.get_mut("type") {
            types.retain(|kind| kind != "null");
        }
    }
    let uml = declarations.get_mut("uml")?;
    *uml = json!({"$ref": "#/$defs/Target"});
    let reach = properties(defs.get_mut("TrojanHorseReach")?)?;
    reach.insert("door".into(), reach["trojan_horse"].clone());
    Some(())
}

fn node_schema(generator: &mut SchemaGenerator) -> Option<Schema> {
    let root = schemars::generate::SchemaSettings::default()
        .for_serialize()
        .into_generator()
        .into_root_schema_for::<Contract>();
    let mut root = serde_json::to_value(root).ok()?;
    let defs = root.as_object_mut()?.remove("$defs")?;
    let mut defs = defs.as_object()?.clone();
    let rules = document_rules(&defs)?;
    document_definitions(&mut defs)?;
    let mut rules = rules;
    prefix(&mut rules);
    let mut scan = json!({"$ref": "#/$defs/NodeDocumentScanScope"});
    scan = nullable(scan);
    let schema = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["schema", "id", "responsibilities", "forbidden_responsibilities"],
        "properties": {
            "schema": {"const": NODE_SCHEMA, "type": "string"},
            "id": {"$ref": "#/$defs/NodeDocumentItemId"},
            "responsibilities": {"type": "array", "items": {"type": "string"}},
            "forbidden_responsibilities": {"type": "array", "items": {"type": "string"}},
            "layer": {"type": ["string", "null"]},
            "public": {"type": ["array", "null"], "items": {"$ref": "#/$defs/NodeDocumentSelector"}},
            "planned": {"type": ["array", "null"], "items": {"$ref": "#/$defs/NodeDocumentSelector"}},
            "requires": {"type": ["array", "null"], "items": {
                "type": "object", "additionalProperties": false,
                "required": ["component", "rationale"],
                "properties": {
                    "component": {"$ref": "#/$defs/NodeDocumentComponentLabel"},
                    "rationale": {"type": "string"},
                    "through": {"type": ["array", "null"], "items": {"$ref": "#/$defs/NodeDocumentSelector"}},
                    "decided_by": {"anyOf": [{"$ref": "#/$defs/NodeDocumentDecidedBy"}, {"type": "null"}]}
                }
            }},
            "scan": scan,
            "decided_by": {"anyOf": [{"$ref": "#/$defs/NodeDocumentDecidedBy"}, {"type": "null"}]},
            "rules": {"type": "array", "items": rules},
            "declarations": {"anyOf": [{"$ref": "#/$defs/NodeDocumentDeclarations"}, {"type": "null"}]}
        }
    });
    for definition in defs.values_mut() {
        prefix(definition);
    }
    let mut pending = BTreeSet::new();
    let mut inserted = BTreeSet::new();
    references(&schema, &mut pending);
    while let Some(name) = pending.pop_first() {
        if inserted.insert(name.clone()) {
            let definition = defs.get(&name)?;
            references(definition, &mut pending);
            generator
                .definitions_mut()
                .insert(format!("NodeDocument{name}"), definition.clone());
        }
    }
    Schema::try_from(schema).ok()
}

impl JsonSchema for Node {
    fn schema_name() -> Cow<'static, str> {
        "Node".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        node_schema(generator).unwrap_or_else(|| Schema::from(false))
    }
}
