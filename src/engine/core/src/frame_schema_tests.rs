// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::path::Path;

use super::{refusal_text, schema, text, PATH, REFUSAL_PATH};

fn shell_gap_kinds() -> String {
    let mut text = String::from(
        "# Archkeel\n# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.\n\
         # SPDX-License-Identifier: MIT\n\n\
         \"\"\"Generated from the core frame schema. Do not edit.\"\"\"\n\n\
         from enum import StrEnum\n\n\n\
         class GapKind(StrEnum):\n\
         \x20\x20\x20\x20\"\"\"Why a part of a run has no decision of the core.\"\"\"\n\n",
    );
    let frame = schema();
    let words = frame["$defs"]["GapKind"]["enum"]
        .as_array()
        .expect("the frame schema names the gap kinds");
    for kind in words {
        let word = kind.as_str().expect("a gap kind is a string");
        let name = word.replace('.', "_").to_ascii_uppercase();
        text.push_str(&format!("    {name} = {word:?}\n"));
    }
    // Keep the two old Python member names while the wire words stay unchanged.
    text.push_str(
        "    HYGIENE_NOT_PORTED = CONTRACT_HYGIENE_NOT_PORTED\n\
         \x20\x20\x20\x20HYGIENE_NOT_READ = CONTRACT_HYGIENE_NOT_READ\n",
    );
    text
}

fn shell_gap_kind_path() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../archkeel/exchange/gap_kind.py")
}

#[test]
fn the_shell_gap_kinds_equal_the_generated_vocabulary() {
    let actual = std::fs::read_to_string(shell_gap_kind_path())
        .expect("the generated shell vocabulary exists at src/archkeel/exchange/gap_kind.py");
    assert_eq!(actual, shell_gap_kinds());
}

#[test]
fn the_committed_frame_schema_equals_the_generated_schema() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PATH);
    let committed = std::fs::read_to_string(path).unwrap_or_default();
    assert!(
        committed == text().expect("the schema is JSON"),
        "the generated frame schema differs from schema/archkeel-core-frame-2.schema.json. Write \
         it with `cargo test -p archkeel-core -- --ignored write_the_frame_schema`"
    );
}

#[test]
fn the_frame_schema_is_closed_and_names_the_ruling_and_the_parts() {
    let value = schema();
    let verification = &value["oneOf"][0];
    assert_eq!(verification["additionalProperties"], false);
    for key in [
        "protocol",
        "mode",
        "outcome",
        "status",
        "rules",
        "engine",
        "self_test",
        "unsupported",
    ] {
        assert!(verification["properties"].get(key).is_some(), "{key}");
    }
    assert!(verification["properties"]["unsupported"]
        .get("$ref")
        .is_some());
    assert!(verification["properties"].get("html").is_none());
    assert!(verification["properties"].get("assuming").is_none());
    check_discovery_and_stopped_schemas(&value);
}

fn check_discovery_and_stopped_schemas(value: &serde_json::Value) {
    let discovery = &value["$defs"]["Discovered"];
    assert_eq!(discovery["properties"]["mode"]["const"], "discovery");
    assert_eq!(discovery["additionalProperties"], false);
    assert!(discovery["properties"].get("coverage").is_some());
    assert!(discovery["properties"].get("status").is_none());
    assert!(discovery["properties"].get("contract_digest").is_none());
    let stopped = value["$defs"]["StoppedScan"]["oneOf"].as_array().unwrap();
    assert_eq!(stopped.len(), 2);
    for branch in stopped {
        assert_eq!(branch["additionalProperties"], false);
        assert!(branch["properties"].get("status").is_none());
        assert!(branch["properties"].get("contract_digest").is_none());
    }
    assert!(value["$defs"]["UnsupportedParts"]["properties"]
        .get("rules")
        .is_some());
}

#[test]
fn cited_record_branches_close_where_the_envelope_fields_are_declared() {
    let value = schema();
    let imports = &value["$defs"]["Record_ImportFact"];
    assert!(imports.get("additionalProperties").is_none());
    for branch in imports["oneOf"].as_array().unwrap() {
        assert_eq!(branch["additionalProperties"], false);
        assert!(branch["properties"].get("id").is_some());
        let required = branch["required"].as_array().unwrap();
        assert_eq!(required.iter().filter(|name| **name == "kind").count(), 1);
    }
}

#[test]
fn required_nullable_parameter_fields_accept_null_but_not_other_types() {
    let value = schema();
    let parameter = &value["$defs"]["Parameter"];
    for name in ["annotation", "default"] {
        assert!(parameter["required"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!(name)));
        assert_eq!(
            parameter["properties"][name]["type"],
            serde_json::json!(["string", "null"]),
            "{name}"
        );
    }
    assert_eq!(parameter["properties"]["name"]["type"], "string");
}

#[test]
fn source_call_trust_is_required_without_a_schema_default() {
    let value = schema();
    let candidate = &value["$defs"]["SourceCallCandidate"];
    assert!(candidate["required"]
        .as_array()
        .unwrap()
        .contains(&serde_json::json!("trust")));
    assert_eq!(
        candidate["properties"]["trust"]["$ref"],
        "#/$defs/NavigationTrust"
    );
    assert!(candidate["properties"]["trust"].get("default").is_none());
}

#[test]
fn archived_source_call_defaults_to_unverified_but_serializes_trust() {
    let archived = serde_json::json!({
        "source_module": "shop.app",
        "target_module": "shop.store",
        "target": "shop.store.save",
        "expression": "save",
        "call_evidence": "EVD-1",
        "declaration_evidence": "EVD-2",
        "call_id": "CALL-1",
        "declaration_id": "DEF-1",
        "binding": {"kind": "module"}
    });
    let candidate: archkeel_facts::nested::SourceCallCandidate =
        serde_json::from_value(archived).unwrap();
    assert_eq!(
        candidate.trust,
        archkeel_facts::nested::NavigationTrust::Unverified
    );
    assert_eq!(
        serde_json::to_value(candidate).unwrap()["trust"],
        "unverified"
    );
}

#[test]
#[ignore = "writes the frame schema file; run it after a change of the frame types"]
fn write_the_frame_schema() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PATH);
    std::fs::write(path, text().expect("the schema is JSON")).expect("written");
    std::fs::write(shell_gap_kind_path(), shell_gap_kinds()).expect("written");
}

#[test]
fn the_committed_refusal_schema_equals_the_generated_schema() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(REFUSAL_PATH);
    let committed = std::fs::read_to_string(path).unwrap_or_default();
    assert!(
        committed == refusal_text().expect("the schema is JSON"),
        "the generated refusal schema differs from schema/archkeel-core-refusal-1.schema.json. \
         Write it with `cargo test -p archkeel-core -- --ignored write_the_refusal_schema`"
    );
}

#[test]
#[ignore = "writes the refusal schema file; run it after a change of the refusal type"]
fn write_the_refusal_schema() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(REFUSAL_PATH);
    std::fs::write(path, refusal_text().expect("the schema is JSON")).expect("written");
}
