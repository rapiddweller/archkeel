// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::path::Path;

use super::{request_schema, request_text, schema, text, PATH, REQUEST_PATH};

#[test]
fn saved_reply_schema_comes_from_the_writer_type() {
    let schema = super::saved_reply_schema();
    let saved = &schema["$defs"]["SavedReply"];
    assert_eq!(saved["properties"]["protocol_version"]["const"], "12.0.0");
    let facts = &schema["$defs"]["SavedFacts"];
    assert!(facts.to_string().contains("written_sites"));
    assert!(facts.to_string().contains("scope_premise"));
    assert_eq!(facts["additionalProperties"], false);
    assert_eq!(facts["properties"]["scope_premise"]["type"], "string");
    assert_eq!(
        facts["properties"]["written_sites"]["$ref"],
        "#/$defs/WrittenSites"
    );
    assert!(schema["$defs"]["WrittenSites"].is_object());
}

#[test]
fn committed_saved_reply_schema_equals_the_writer_type() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(super::SAVED_REPLY_PATH);
    let expected = serde_json::to_string_pretty(&super::saved_reply_schema()).unwrap() + "\n";
    assert_eq!(std::fs::read_to_string(path).unwrap(), expected);
}

#[test]
#[ignore = "writes the schema file for protocol 12"]
fn write_saved_reply_schema() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(super::SAVED_REPLY_PATH);
    let text = serde_json::to_string_pretty(&super::saved_reply_schema()).unwrap() + "\n";
    std::fs::write(path, text).unwrap();
}

/// The words of a closed vocabulary: a plain `enum`, or a `oneOf` of `const` words once the
/// variants carry documents.
fn words(definition: &serde_json::Value) -> Vec<&str> {
    match definition["enum"].as_array() {
        Some(list) => list.iter().filter_map(|word| word.as_str()).collect(),
        None => definition["oneOf"]
            .as_array()
            .expect("the list of words")
            .iter()
            .filter_map(|word| word["const"].as_str())
            .collect(),
    }
}

fn committed() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PATH);
    std::fs::read_to_string(&path).unwrap_or_default()
}

#[test]
fn the_committed_schema_equals_the_generated_schema() {
    let generated = text().expect("the schema is JSON");
    assert!(
        committed() == generated,
        "the generated schema differs from {PATH}: a published schema never changes (AD-345). \
         Write a first schema with `cargo test -p archkeel-facts -- --ignored write_the_schema`"
    );
}

#[test]
fn the_schema_defines_each_section_and_the_closed_vocabularies() {
    let value = schema();
    let definitions = value["$defs"].as_object().expect("a bundle of definitions");
    for name in [
        "Section",
        "Record_ImportFact",
        "Record_GapFact",
        "ImportData",
        "Kind",
        "ReasonCode",
    ] {
        assert!(definitions.contains_key(name), "no definition {name}");
    }
    let kinds = words(&definitions["Kind"]);
    assert_eq!(kinds.len(), crate::vocab::Kind::ALL.len());
    assert!(kinds.contains(&"exception_gap"));
    // The edge of a macro template is its own kind, so no cycle or layer rule reads it (AD-349).
    assert!(kinds.contains(&"macro_body"));
    // A `macro_rules!` definition is not a function: the report shows it as a macro (AD-351).
    assert!(kinds.contains(&"macro"));
    assert!(!kinds.contains(&"SyntaxError"));
}

#[test]
#[ignore = "writes the schema file; run it only for a new protocol"]
fn write_the_schema() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PATH);
    std::fs::write(path, text().expect("the schema is JSON")).expect("the schema is written");
}

#[test]
fn the_committed_request_schema_equals_the_generated_schema() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(REQUEST_PATH);
    let committed = std::fs::read_to_string(path).unwrap_or_default();
    assert!(
        committed == request_text().expect("the schema is JSON"),
        "the generated request schema differs from {REQUEST_PATH}. A request change needs a new \
         protocol version. Write it with `cargo test -p archkeel-facts -- --ignored \
         write_the_request_schema`"
    );
}

#[test]
fn the_request_schema_lists_the_versions_of_the_one_list() {
    let value = request_schema();
    let versions = words(&value["$defs"]["Version"]);
    let listed: Vec<&str> = crate::protocol::Version::ALL
        .iter()
        .map(|version| version.as_str())
        .collect();
    assert_eq!(versions, listed);
}

#[test]
fn every_request_version_gets_the_reply_of_protocol_11() {
    use crate::envelope::ProtocolVersion;
    use crate::protocol::reply_version;
    use crate::protocol::Version;
    // AD-688: each native collector writes the 11.0.0 reply with its validation block.
    for version in Version::ALL {
        let reply = reply_version(*version).compressed();
        assert_eq!(reply, Some(ProtocolVersion::V11), "{version:?}");
    }
    assert_eq!(Version::V3.compressed(), None);
}

#[test]
#[ignore = "writes the request schema file; run it only for a new request"]
fn write_the_request_schema() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(REQUEST_PATH);
    std::fs::write(path, request_text().expect("the schema is JSON")).expect("written");
}
