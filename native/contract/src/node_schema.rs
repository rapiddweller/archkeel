// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The schema of the node document written by the contract serializer.

use std::borrow::Cow;
use std::collections::BTreeSet;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde_json::{json, Map, Value};

use crate::{rule_forms, Contract, RuleKind, NODE_SCHEMA};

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

fn rule_text(fields: &mut Map<String, Value>, kind: RuleKind) -> Option<()> {
    for name in ["id", "rationale"] {
        fields
            .get_mut(name)?
            .as_object_mut()?
            .insert("pattern".into(), json!("\\S"));
    }
    if kind != RuleKind::FileSize {
        for name in ["source", "target", "dependency", "root"] {
            if let Some(value) = fields.get_mut(name) {
                value
                    .as_object_mut()?
                    .insert("pattern".into(), json!("\\S"));
            }
        }
    }
    if let Some(provenance) = fields.get_mut("provenance").and_then(Value::as_object_mut) {
        provenance.insert("minItems".into(), json!(1));
        provenance.insert("uniqueItems".into(), json!(true));
        provenance
            .get_mut("items")?
            .as_object_mut()?
            .insert("pattern".into(), json!("\\S"));
    }
    Some(())
}

fn rule_bounds(fields: &mut Map<String, Value>, kind: RuleKind) -> Option<()> {
    rule_text(fields, kind)?;
    let constrained: &[(&str, u64)] = match kind {
        RuleKind::LayerOrder => &[("layers", 1), ("components", 1)],
        RuleKind::NoComponentCycles => &[("components", 1)],
        RuleKind::SiblingIsolation => &[("members", 2)],
        RuleKind::UnusedPublic => &[("item_kinds", 1)],
        RuleKind::ForbiddenConstruct => &[("constructs", 1)],
        _ => &[],
    };
    if kind == RuleKind::FileSize {
        fields
            .get_mut("max_lines")?
            .as_object_mut()?
            .insert("minimum".into(), json!(1));
    }
    for field in ["allowed_sources", "exact_sources"] {
        if let Some(schema) = fields.get_mut(field) {
            let schema = schema.as_object_mut()?;
            schema.insert("uniqueItems".into(), json!(true));
            schema
                .get_mut("items")?
                .as_object_mut()?
                .insert("pattern".into(), json!("\\S"));
        }
    }
    for (field, minimum) in constrained {
        let schema = fields.get_mut(*field)?.as_object_mut()?;
        schema.insert("minItems".into(), json!(minimum));
        schema.insert("uniqueItems".into(), json!(true));
        schema
            .get_mut("items")?
            .as_object_mut()?
            .insert("pattern".into(), json!("\\S"));
        if kind == RuleKind::LayerOrder && *field == "components" {
            schema.insert("type".into(), json!("array"));
        }
    }
    Some(())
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
        rule_bounds(&mut fields, form.kind)?;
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
    uml_text(defs)?;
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
    declaration_text(defs)?;
    document_paths(defs)
}

fn declaration_text(defs: &mut Map<String, Value>) -> Option<()> {
    for (name, fields) in [
        ("MeasurementBudget", &[][..]),
        ("FacadeBudget", &["component"][..]),
        ("CouplingBudget", &["source", "target"][..]),
    ] {
        let schema = properties(defs.get_mut(name)?)?;
        for field in fields {
            schema
                .get_mut(*field)?
                .as_object_mut()?
                .insert("pattern".into(), json!("\\S"));
        }
        let provenance = schema.get_mut("provenance")?.as_object_mut()?;
        provenance.insert("minItems".into(), json!(1));
        provenance.insert("uniqueItems".into(), json!(true));
        provenance
            .get_mut("items")?
            .as_object_mut()?
            .insert("pattern".into(), json!("\\S"));
    }
    let compat = properties(defs.get_mut("Compat")?)?;
    for name in ["module", "target"] {
        compat.get_mut(name)?.as_object_mut()?.insert(
            "pattern".into(),
            json!(r"^[A-Za-z_][A-Za-z0-9_]*(\.[A-Za-z_][A-Za-z0-9_]*)*$"),
        );
    }
    let external_user = properties(defs.get_mut("ExternalUser")?)?;
    for name in ["consumer", "rationale"] {
        external_user
            .get_mut(name)?
            .as_object_mut()?
            .insert("pattern".into(), json!("\\S"));
    }
    external_user
        .get_mut("symbol")?
        .as_object_mut()?
        .insert("pattern".into(), json!("^[\\s\\S]+:[\\s\\S]+$"));
    Some(())
}

fn uml_text(defs: &mut Map<String, Value>) -> Option<()> {
    for (name, fields) in [
        (
            "Entity",
            &[
                "id",
                "qualified_name",
                "language",
                "parent_id",
                "annotation",
                "initializer",
                "file_path",
            ][..],
        ),
        (
            "Relationship",
            &["id", "source_id", "target_id", "expression", "reason"][..],
        ),
        ("TargetScope", &["scope_id", "rationale"][..]),
        ("Parameter", &["name", "annotation"][..]),
        ("Visibility", &["spelling"][..]),
        ("Signature", &["returns"][..]),
    ] {
        let fields_schema = properties(defs.get_mut(name)?)?;
        for field in fields {
            fields_schema
                .get_mut(*field)?
                .as_object_mut()?
                .insert("pattern".into(), json!("\\S"));
        }
    }
    for (name, fields) in [
        (
            "Entity",
            &[
                "modifiers",
                "responsibilities",
                "evidence_ids",
                "provenance",
                "record_ids",
            ][..],
        ),
        (
            "Relationship",
            &[
                "candidate_ids",
                "evidence_ids",
                "provenance",
                "record_ids",
                "through",
            ][..],
        ),
        (
            "TargetScope",
            &["entity_kinds", "relationship_kinds", "provenance"][..],
        ),
    ] {
        let fields_schema = properties(defs.get_mut(name)?)?;
        for field in fields {
            let list = fields_schema.get_mut(*field)?.as_object_mut()?;
            list.insert("uniqueItems".into(), json!(true));
            list.get_mut("items")?
                .as_object_mut()?
                .insert("pattern".into(), json!("\\S"));
        }
    }
    Some(())
}

fn document_paths(defs: &mut Map<String, Value>) -> Option<()> {
    let scan = properties(defs.get_mut("ScanScope")?)?;
    scan.get_mut("language")?
        .as_object_mut()?
        .insert("pattern".into(), json!("\\S"));
    let roots = scan.get_mut("roots")?.as_object_mut()?;
    roots.insert("minItems".into(), json!(1));
    roots.insert("uniqueItems".into(), json!(true));
    roots.get_mut("items")?.as_object_mut()?.insert(
        "pattern".into(),
        json!(r"^(?:\.|(?=[\s\S]*\S)(?!/)(?![\s\S]*(?:^|/)\.{1,2}(?:/|$))(?![\s\S]*//)(?![\s\S]*\/$)[^\\:\u0000]+)$"),
    );
    let tsconfig = scan.get_mut("tsconfig")?.as_object_mut()?;
    tsconfig.insert("type".into(), json!("string"));
    tsconfig.insert(
        "pattern".into(),
        json!(r"^(?=[\s\S]*\S)(?!/)(?![\s\S]*(?:^|/)\.{1,2}(?:/|$))(?![\s\S]*//)(?![\s\S]*\/$)[^\\:\u0000]+$"),
    );
    let source = properties(defs.get_mut("FileSource")?)?;
    for name in ["include", "exclude"] {
        let list = source.get_mut(name)?.as_object_mut()?;
        list.insert("uniqueItems".into(), json!(true));
        list.get_mut("items")?
            .as_object_mut()?
            .insert(
                "pattern".into(),
                json!(r"^(?=[\s\S]*\S)(?!/)(?![\s\S]*(?:^|/)\.{1,2}(?:/|$))(?![\s\S]*//)(?![\s\S]*\/$)(?![\s\S]*(?:^|/)[^/]*\*\*[^/]+(?:/|$))(?![\s\S]*(?:^|/)[^/]+\*\*[^/]*(?:/|$))[^\\:\u0000?\[\]]+$"),
            );
        if name == "include" {
            list.insert("minItems".into(), json!(1));
        }
    }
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
            "id": {"type": "string", "pattern": "^[a-z0-9][a-z0-9_-]*$"},
            "responsibilities": {"type": "array", "uniqueItems": true, "items": {"type": "string", "pattern": "\\S"}},
            "forbidden_responsibilities": {"type": "array", "uniqueItems": true, "items": {"type": "string", "pattern": "\\S"}},
            "layer": {"type": ["string", "null"], "pattern": "\\S"},
            "public": {"type": ["array", "null"], "uniqueItems": true, "items": {"type": "string", "pattern": "^[A-Za-z_][A-Za-z0-9_]*(\\.[A-Za-z_][A-Za-z0-9_]*)*(:[A-Za-z_][A-Za-z0-9_]*)?$"}},
            "planned": {"type": ["array", "null"], "uniqueItems": true, "items": {"type": "string", "pattern": "^[A-Za-z_][A-Za-z0-9_]*(\\.[A-Za-z_][A-Za-z0-9_]*)*(:[A-Za-z_][A-Za-z0-9_]*)?$"}},
            "requires": {"type": ["array", "null"], "items": {
                "type": "object", "additionalProperties": false,
                "required": ["component", "rationale"],
                "properties": {
                    "component": {"type": "string", "pattern": "\\S"},
                    "rationale": {"type": "string", "pattern": "\\S"},
                    "through": {"type": "array", "uniqueItems": true, "items": {"type": "string", "pattern": "\\S"}},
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

/// The shared grammar of rules and declarations. Only its schema exists: the marker-6 schema takes the definitions
/// of the rule forms and of the declarations from it.
pub(crate) struct RuleGrammar;

impl JsonSchema for RuleGrammar {
    fn schema_name() -> Cow<'static, str> {
        "RuleGrammar".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        node_schema(generator).unwrap_or_else(|| Schema::from(false))
    }
}
