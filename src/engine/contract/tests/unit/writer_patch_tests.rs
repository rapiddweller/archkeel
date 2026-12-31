// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! #3301: minimal byte-span patching keeps unrelated contract formatting intact.

use std::cell::RefCell;

use super::tests::{node, snapshot, Memory};
use super::*;

fn store_with(node_path: &str, node_bytes: &[u8]) -> Memory {
    let mut files = BTreeMap::new();
    files.insert(NODE_FILE.to_owned(), node("app"));
    files.insert(node_path.to_owned(), node_bytes.to_vec());
    Memory {
        files: RefCell::new(files),
        refuse: None,
        at_lock: RefCell::new(None),
    }
}

fn apply_edit(store: &Memory, edit: Value) -> Result<Receipt, WriteError> {
    let expected = read_revision(store).expect("the tree assembles");
    edit_contract(store, &expected, edit.to_string().as_bytes())
}

fn assert_same_json(actual: &[u8], expected_doc: &Value) {
    let actual_val: Value = serde_json::from_slice(actual).expect("patched bytes are valid JSON");
    assert_eq!(actual_val, *expected_doc);
}

#[test]
fn issue_3301_fixture_changes_only_the_inserted_operation_line() {
    let node_path = format!("native/orders/{NODE_FILE}");
    let original = concat!(
        "{\n",
        "  \"schema\": \"archkeel-contract-6\",\n",
        "  \"id\": \"orders\",\n",
        "  \"responsibilities\": [\"Own order persistence.\"],\n",
        "  \"owns\": [\"native/orders/**\"],\n",
        "  \"provides\": [\n",
        "    {\n",
        "      \"id\": \"queries\",\n",
        "      \"operations\": [\n",
        "        {\"name\": \"count\", \"binding\": \"orders:count\"}\n",
        "      ]\n",
        "    }\n",
        "  ]\n",
        "}\n",
    );
    let store = store_with(&node_path, original.as_bytes());
    let op = json!({"name": "list", "binding": "orders:list"});
    let receipt = apply_edit(
        &store,
        json!({"op": "add_operation", "component": "orders", "interface": "queries", "operation": op}),
    )
    .unwrap();
    assert_eq!(receipt.files, std::slice::from_ref(&node_path));

    let written = String::from_utf8(snapshot(&store)[&node_path].clone()).unwrap();
    let needle = "        {\"name\": \"count\", \"binding\": \"orders:count\"}";
    let expected = original.replace(
        needle,
        &format!("{needle},\n        {{\"name\": \"list\", \"binding\": \"orders:list\"}}"),
    );
    assert_eq!(written, expected);

    let mut expected_doc: Value = serde_json::from_str(original).unwrap();
    expected_doc["provides"][0]["operations"]
        .as_array_mut()
        .unwrap()
        .push(op);
    assert_same_json(written.as_bytes(), &expected_doc);
}

#[test]
fn expanded_multiline_operation_keeps_existing_object_and_matches_indent() {
    let node_path = format!("native/orders/{NODE_FILE}");
    let original = concat!(
        "{\n",
        "  \"schema\": \"archkeel-contract-6\",\n",
        "  \"id\": \"orders\",\n",
        "  \"responsibilities\": [\"Own orders.\"],\n",
        "  \"provides\": [\n",
        "    {\n",
        "      \"id\": \"queries\",\n",
        "      \"operations\": [\n",
        "        {\n",
        "          \"name\": \"count\",\n",
        "          \"binding\": \"orders:count\"\n",
        "        }\n",
        "      ]\n",
        "    }\n",
        "  ]\n",
        "}\n",
    );
    let store = store_with(&node_path, original.as_bytes());
    let op = json!({"name": "list", "binding": "orders:list"});
    apply_edit(
        &store,
        json!({"op": "add_operation", "component": "orders", "interface": "queries", "operation": op}),
    )
    .unwrap();

    let written = String::from_utf8(snapshot(&store)[&node_path].clone()).unwrap();
    let expected = original.replace(
        "        }\n      ]",
        "        },\n        {\n          \"name\": \"list\",\n          \"binding\": \"orders:list\"\n        }\n      ]",
    );
    assert_eq!(written, expected);

    let mut expected_doc: Value = serde_json::from_str(original).unwrap();
    expected_doc["provides"][0]["operations"]
        .as_array_mut()
        .unwrap()
        .push(op);
    assert_same_json(written.as_bytes(), &expected_doc);
}

#[test]
fn single_line_and_empty_operations_arrays_stay_single_line() {
    let node_path = format!("native/orders/{NODE_FILE}");
    let one = "{\"schema\": \"archkeel-contract-6\", \"id\": \"orders\", \"responsibilities\": [\"Own.\"], \"provides\": [{\"id\": \"queries\", \"operations\": [{\"name\": \"count\", \"binding\": \"orders:count\"}]}]}\n";
    let store_one = store_with(&node_path, one.as_bytes());
    let op = json!({"name": "list", "binding": "orders:list"});
    apply_edit(
        &store_one,
        json!({"op": "add_operation", "component": "orders", "interface": "queries", "operation": op}),
    )
    .unwrap();
    let written_one = String::from_utf8(snapshot(&store_one)[&node_path].clone()).unwrap();
    let expected_one = one.replace(
        "{\"name\": \"count\", \"binding\": \"orders:count\"}]}]}",
        "{\"name\": \"count\", \"binding\": \"orders:count\"}, {\"name\": \"list\", \"binding\": \"orders:list\"}]}]}",
    );
    assert_eq!(written_one, expected_one);

    // Direct patch check for empty `[]` and `[ ]` (parser requires non-empty `provides.operations`).
    let empty_raw = br#"{"id": "orders", "operations": []}"#;
    let patched_empty = patch::insert_into_array(
        empty_raw,
        &[patch::Step::Key("operations")],
        &json!({"name": "list"}),
    )
    .unwrap();
    assert_eq!(
        String::from_utf8(patched_empty).unwrap(),
        r#"{"id": "orders", "operations": [{"name": "list"}]}"#
    );

    let spaced_empty_raw = br#"{"id": "orders", "operations": [ ]}"#;
    let patched_spaced = patch::insert_into_array(
        spaced_empty_raw,
        &[patch::Step::Key("operations")],
        &json!({"name": "list"}),
    )
    .unwrap();
    assert_eq!(
        String::from_utf8(patched_spaced).unwrap(),
        r#"{"id": "orders", "operations": [{"name": "list"}]}"#
    );
}

#[test]
fn strings_with_delimiters_and_escapes_do_not_confuse_the_scanner() {
    let node_path = format!("native/orders/{NODE_FILE}");
    let original = concat!(
        "{\n",
        "  \"schema\": \"archkeel-contract-6\",\n",
        "  \"id\": \"orders\",\n",
        "  \"responsibilities\": [\"Handle ], }, comma, \\\"quote\\\", \\\\slash, and \\u005d.\"],\n",
        "  \"provides\": [\n",
        "    {\n",
        "      \"id\": \"a\\u002db\",\n",
        "      \"operations\": [\n",
        "        {\"name\": \"count\", \"binding\": \"orders:count\"}\n",
        "      ]\n",
        "    }\n",
        "  ]\n",
        "}\n",
    );
    let store = store_with(&node_path, original.as_bytes());
    let op = json!({"name": "list", "binding": "orders:list"});
    apply_edit(
        &store,
        json!({"op": "add_operation", "component": "orders", "interface": "a-b", "operation": op}),
    )
    .unwrap();

    let written = String::from_utf8(snapshot(&store)[&node_path].clone()).unwrap();
    let needle = "        {\"name\": \"count\", \"binding\": \"orders:count\"}";
    let expected = original.replace(
        needle,
        &format!("{needle},\n        {{\"name\": \"list\", \"binding\": \"orders:list\"}}"),
    );
    assert_eq!(written, expected);

    let mut expected_doc: Value = serde_json::from_str(original).unwrap();
    expected_doc["provides"][0]["operations"]
        .as_array_mut()
        .unwrap()
        .push(op);
    assert_same_json(written.as_bytes(), &expected_doc);

    // Direct patch check when an operation string itself holds delimiters and JSON escapes.
    let escaped_op_raw = concat!(
        "{\n",
        "  \"provides\": [\n",
        "    {\n",
        "      \"id\": \"a\\u002db\",\n",
        "      \"operations\": [\n",
        "        {\"name\": \"count\", \"binding\": \"orders:count]\\\",}\\\\\\u005d\"}\n",
        "      ]\n",
        "    }\n",
        "  ]\n",
        "}\n",
    );
    let patched = patch::insert_into_array(
        escaped_op_raw.as_bytes(),
        &[
            patch::Step::Key("provides"),
            patch::Step::ArrayMatch {
                key: "id",
                value: "a-b".to_owned(),
            },
            patch::Step::Key("operations"),
        ],
        &json!({"name": "list", "binding": "orders:list"}),
    )
    .unwrap();
    let escaped_needle =
        "        {\"name\": \"count\", \"binding\": \"orders:count]\\\",}\\\\\\u005d\"}";
    assert_eq!(
        String::from_utf8(patched).unwrap(),
        escaped_op_raw.replace(
            escaped_needle,
            &format!(
                "{escaped_needle},\n        {{\"name\": \"list\", \"binding\": \"orders:list\"}}"
            ),
        )
    );
}

#[test]
fn crlf_and_missing_trailing_newline_are_preserved_verbatim() {
    let node_path = format!("native/orders/{NODE_FILE}");
    let original = concat!(
        "{\r\n",
        "  \"schema\": \"archkeel-contract-6\",\r\n",
        "  \"id\": \"orders\",\r\n",
        "  \"responsibilities\": [\"Own orders.\"],\r\n",
        "  \"provides\": [\r\n",
        "    {\r\n",
        "      \"id\": \"queries\",\r\n",
        "      \"operations\": [\r\n",
        "        {\"name\": \"count\", \"binding\": \"orders:count\"}\r\n",
        "      ]\r\n",
        "    }\r\n",
        "  ]\r\n",
        "}",
    );
    let store = store_with(&node_path, original.as_bytes());
    let op = json!({"name": "list", "binding": "orders:list"});
    apply_edit(
        &store,
        json!({"op": "add_operation", "component": "orders", "interface": "queries", "operation": op}),
    )
    .unwrap();

    let written = String::from_utf8(snapshot(&store)[&node_path].clone()).unwrap();
    assert!(!written.ends_with('\n'));
    let needle = "        {\"name\": \"count\", \"binding\": \"orders:count\"}";
    let expected = original.replace(
        needle,
        &format!("{needle},\r\n        {{\"name\": \"list\", \"binding\": \"orders:list\"}}"),
    );
    assert_eq!(written, expected);
}

#[test]
fn invalid_stale_duplicate_and_misplaced_edits_still_write_nothing() {
    let node_path = format!("native/orders/{NODE_FILE}");
    let original = concat!(
        "{\n",
        "  \"schema\": \"archkeel-contract-6\",\n",
        "  \"id\": \"orders\",\n",
        "  \"responsibilities\": [\"Own orders.\"],\n",
        "  \"provides\": [\n",
        "    {\n",
        "      \"id\": \"queries\",\n",
        "      \"operations\": [\n",
        "        {\"name\": \"count\", \"binding\": \"orders:count\"}\n",
        "      ]\n",
        "    }\n",
        "  ]\n",
        "}\n",
    );
    let store = store_with(&node_path, original.as_bytes());
    let before = snapshot(&store);
    let current = read_revision(&store).unwrap();

    // Stale revision.
    let stale_err = edit_contract(
        &store,
        "stale:none",
        br#"{"op":"add_operation","component":"orders","interface":"queries","operation":{"name":"list"}}"#,
    )
    .unwrap_err();
    assert!(matches!(stale_err, WriteError::Stale { .. }));
    assert_eq!(snapshot(&store), before);

    // Invalid operation schema (bad name).
    let bad_schema = apply_edit(
        &store,
        json!({"op": "add_operation", "component": "orders", "interface": "queries", "operation": {"name": "bad name"}}),
    )
    .unwrap_err();
    assert!(matches!(bad_schema, WriteError::Invalid(_)));
    assert_eq!(snapshot(&store), before);

    // Duplicate operation name.
    let dup = apply_edit(
        &store,
        json!({"op": "add_operation", "component": "orders", "interface": "queries", "operation": {"name": "count"}}),
    )
    .unwrap_err();
    assert!(matches!(dup, WriteError::Invalid(_)));
    assert_eq!(snapshot(&store), before);

    // Misplaced ownership (SM22).
    let mut bad_owner: Value = serde_json::from_str(original).unwrap();
    bad_owner["owns"] = json!(["native/other/lib.rs"]);
    store
        .write(&node_path, bad_owner.to_string().as_bytes())
        .unwrap();
    let bad_before = snapshot(&store);
    let misplaced = edit_contract(
        &store,
        &current,
        br#"{"op":"add_operation","component":"orders","interface":"queries","operation":{"name":"list"}}"#,
    )
    .unwrap_err();
    assert!(matches!(misplaced, WriteError::Invalid(msg) if msg.contains("SM22")));
    assert_eq!(snapshot(&store), bad_before);
}

#[test]
fn other_array_appends_preserve_unrelated_formatting_and_fallback_when_absent() {
    let node_path = format!("native/orders/{NODE_FILE}");
    let original = concat!(
        "{\n",
        "  \"schema\": \"archkeel-contract-6\",\n",
        "  \"id\": \"orders\",\n",
        "  \"responsibilities\": [\"Own orders.\"],\n",
        "  \"forbidden_responsibilities\": [\"Read billing.\"],\n",
        "  \"types\": [{\"kind\": \"opaque\", \"name\": \"OrderId\"}],\n",
        "  \"provides\": [{\"id\": \"queries\", \"operations\": [{\"name\": \"count\", \"binding\": \"orders:count\"}]}]\n",
        "}\n",
    );
    let store = store_with(&node_path, original.as_bytes());
    apply_edit(
        &store,
        json!({"op": "add_responsibility", "component": "orders", "text": "Keep history."}),
    )
    .unwrap();
    apply_edit(
        &store,
        json!({"op": "add_forbidden_responsibility", "component": "orders", "text": "Send email."}),
    )
    .unwrap();
    apply_edit(
        &store,
        json!({"op": "add_type", "component": "orders", "data_type": {"kind": "opaque", "name": "LineId"}}),
    )
    .unwrap();
    let written = String::from_utf8(snapshot(&store)[&node_path].clone()).unwrap();
    assert!(
        written.contains("\"responsibilities\": [\"Own orders.\", \"Keep history.\"]"),
        "{written}"
    );
    assert!(
        written.contains("\"forbidden_responsibilities\": [\"Read billing.\", \"Send email.\"]"),
        "{written}"
    );
    assert!(
        written.contains("\"types\": [{\"kind\": \"opaque\", \"name\": \"OrderId\"}, {\"kind\": \"opaque\", \"name\": \"LineId\"}]"),
        "{written}"
    );
    assert!(
        written.contains(
            "\"provides\": [{\"id\": \"queries\", \"operations\": [{\"name\": \"count\", \"binding\": \"orders:count\"}]}]"
        ),
        "{written}"
    );

    // Absent optional array (`rules` on root) falls back to `pretty(&document)`.
    let root_rule = json!({"id": "NO-CYCLES", "kind": "no_component_cycles", "rationale": "Stay acyclic.", "decided_by": "agent", "provenance": ["AD-1"]});
    apply_edit(&store, json!({"op": "add_rule", "rule": root_rule})).unwrap();
    let root_after_first = String::from_utf8(snapshot(&store)[NODE_FILE].clone()).unwrap();
    assert!(root_after_first.contains("\"NO-CYCLES\""));

    // Existing `rules` array gets patched minimally.
    let second_rule = json!({"id": "NO-CYCLES-2", "kind": "no_component_cycles", "rationale": "Still acyclic.", "decided_by": "agent", "provenance": ["AD-1"]});
    let mut compact_root = serde_json::from_str::<Value>(&root_after_first).unwrap();
    compact_root["rules"] = json!([root_rule]);
    let compact_root_text = format!(
        "{{\n  \"schema\": \"archkeel-contract-6\",\n  \"id\": \"app\",\n  \"responsibilities\": [\"Own its directory.\"],\n  \"rules\": [\n    {}\n  ]\n}}\n",
        serde_json::to_string(&root_rule).unwrap()
    );
    store
        .write(NODE_FILE, compact_root_text.as_bytes())
        .unwrap();
    apply_edit(&store, json!({"op": "add_rule", "rule": second_rule})).unwrap();
    let root_after_second = String::from_utf8(snapshot(&store)[NODE_FILE].clone()).unwrap();
    assert!(root_after_second.contains("\"responsibilities\": [\"Own its directory.\"]"));
    let expected_root_doc = {
        let mut doc = compact_root;
        doc["rules"].as_array_mut().unwrap().push(second_rule);
        doc
    };
    assert_same_json(root_after_second.as_bytes(), &expected_root_doc);

    // `add_grant` on existing `requires` array stays minimal.
    let consumer_path = format!("native/api/{NODE_FILE}");
    let consumer = concat!(
        "{\n",
        "  \"schema\": \"archkeel-contract-6\",\n",
        "  \"id\": \"api\",\n",
        "  \"responsibilities\": [\"Serve.\"],\n",
        "  \"requires\": [\n",
        "    {\"component\": \"orders\", \"rationale\": \"Read.\", \"through\": [\"queries.count\"]}\n",
        "  ]\n",
        "}\n",
    );
    store.write(&consumer_path, consumer.as_bytes()).unwrap();
    let mut second_node =
        json!({"schema": NODE_SCHEMA, "id": "billing", "responsibilities": ["Bill."]});
    second_node["provides"] =
        json!([{"id": "fees", "operations": [{"name": "calc", "binding": "billing:calc"}]}]);
    let billing_path = format!("native/billing/{NODE_FILE}");
    store
        .write(&billing_path, second_node.to_string().as_bytes())
        .unwrap();
    apply_edit(
        &store,
        json!({"op": "add_grant", "component": "api", "grant": {"component": "billing", "rationale": "Fee.", "through": ["fees.calc"]}}),
    )
    .unwrap();
    let consumer_after = String::from_utf8(snapshot(&store)[&consumer_path].clone()).unwrap();
    assert!(consumer_after.contains("\"responsibilities\": [\"Serve.\"]"));
    assert!(consumer_after.contains("{\"component\": \"orders\", \"rationale\": \"Read.\", \"through\": [\"queries.count\"]},\n"));
}
