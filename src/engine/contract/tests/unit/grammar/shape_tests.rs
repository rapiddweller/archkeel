// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use sha2::{Digest, Sha256};

use super::schema_tests::{canonical, FROZEN_FILE};
use super::*;
use crate::grammar::schema::grammar_schema;

#[test]
#[ignore = "writes the contract schema to ARCHKEEL_CONTRACT_SCHEMA_OUT"]
fn write_the_contract_schema() {
    let path = std::env::var_os("ARCHKEEL_CONTRACT_SCHEMA_OUT").expect("output path");
    let mut published: Value = serde_json::from_str(FROZEN_FILE).expect("published schema");
    let schema = grammar_schema().expect("generated schema");
    published["$id"] = schema["$id"].clone();
    published["title"] = schema["title"].clone();
    published["description"] = schema["description"].clone();
    published["x-generated"]["from"] = schema["x-generated"]["from"].clone();
    published["x-semantic"] = schema["x-semantic"].clone();
    let defs = schema["$defs"].as_object().expect("generated definitions");
    let published_defs = published["$defs"]
        .as_object_mut()
        .expect("published definitions");
    published_defs.retain(|name, _| defs.contains_key(name));
    published_defs.extend(defs.clone());
    let mut names: Vec<_> = defs
        .keys()
        .filter(|key| !matches!(key.as_str(), "ChildNode" | "RootNode" | "LayoutFile"))
        .collect();
    names.sort();
    published["x-generated"]["defs"] = json!(names);
    let text = serde_json::to_string_pretty(&published).expect("schema JSON") + "\n";
    let grammar = json!({"$defs": schema["$defs"], "x-semantic": schema["x-semantic"]});
    println!(
        "FROZEN_GRAMMAR_DIGEST = {:x}",
        Sha256::digest(canonical(&grammar).as_bytes())
    );
    println!("FROZEN_FILE_SHA256 = {:x}", Sha256::digest(text.as_bytes()));
    std::fs::write(path, text).expect("written");
}

#[test]
fn interface_member_grants_refuse_empty_invalid_inactive_and_overlapping_rights() {
    use crate::testing::{node, tree};

    let mut provider = node("provider");
    provider["types"] = json!([
        {"kind":"opaque", "name":"Id", "binding":"app.provider:Id",
            "methods":[{"name":"read"}, {"name":"later", "lifecycle":"planned"}]},
        {"kind":"opaque", "name":"Future", "binding":"app.provider:Future", "lifecycle":"planned"},
        {"kind":"opaque", "name":"Unbound"},
        {"kind":"external", "name":"Other", "reference":"app.other:Other"}
    ]);
    provider["provides"] = json!([
        {"id":"identifiers","operations":[],"uses":[{"type":"Id","members":["read"]}]},
        {"id":"other","operations":[],"uses":[{"type":"Id","members":["read"]}]},
        {"id":"ops","operations":[{"name":"read","binding":"app.provider.Id:read"}]}
    ]);
    let mut consumer = node("consumer");
    consumer["requires"] = json!([
        {"component":"provider","rationale":"Read identifiers.","through":["identifiers"]}
    ]);
    let build = |provider: Value, consumer: Value| {
        tree(&[
            ("", node("root")),
            ("provider", provider),
            ("consumer", consumer),
        ])
    };
    for (value, clue) in [
        (Value::Null, "invalid type"),
        (json!([]), "at least 1 item"),
        (
            json!([{"type":"Id","members":[]}]),
            "must name at least one member",
        ),
        (
            json!([{"type":"Id","members":["hidden"]}]),
            "declares no member",
        ),
        (
            json!([{"type":"Id","members":["later"]}]),
            "planned or ambiguous",
        ),
        (
            json!([{"type":"Future","members":["read"]}]),
            "no active local binding",
        ),
        (
            json!([{"type":"Unbound","members":["read"]}]),
            "no active local binding",
        ),
        (
            json!([{"type":"Other","members":["read"]}]),
            "no active local binding",
        ),
        (
            json!([{"type":"Missing","members":["read"]}]),
            "undeclared type",
        ),
        (
            json!([{"type":"Id","members":["read","read"]}]),
            "items are not unique",
        ),
        (
            json!([{"type":"Id","members":["read"]},{"type":"Id","members":["read"]}]),
            "twice",
        ),
    ] {
        let mut probe = provider.clone();
        probe["provides"][0]["uses"] = value;
        let error = build(probe, consumer.clone()).unwrap_err().to_string();
        assert!(error.contains(clue), "{error}");
    }
    let ambiguous = json!({"kind":"opaque","name":"Alias","binding":"app.provider:Id"});
    let mut probe = provider.clone();
    probe["types"].as_array_mut().unwrap().push(ambiguous);
    let error = build(probe, consumer.clone()).unwrap_err().to_string();
    assert!(error.contains("ambiguous binding"), "{error}");
    let mut probe = provider.clone();
    probe["lifecycle"] = json!("planned");
    let error = build(probe, consumer.clone()).unwrap_err().to_string();
    assert!(
        error.contains("cannot publish members on a planned component"),
        "{error}"
    );
    let mut probe = provider.clone();
    probe["provides"][0]["operations"] = provider["provides"][2]["operations"].clone();
    let error = build(probe, consumer.clone()).unwrap_err().to_string();
    assert!(error.contains("overlaps an operation"), "{error}");
    for selector in ["other", "ops.read"] {
        let mut probe = consumer.clone();
        probe["requires"][0]["through"] = json!(["identifiers", selector]);
        let error = build(provider.clone(), probe).unwrap_err().to_string();
        assert!(error.contains("overlapping grant"), "{error}");
    }
    consumer["requires"][0]["uses"] = json!([{"type":"Id","members":[]}]);
    let error = build(provider, consumer).unwrap_err().to_string();
    assert!(error.contains("overlapping grant"), "{error}");
}

#[test]
fn structural_mode_is_an_explicit_root_choice() {
    let mut document = root();
    document["contract_mode"] = json!("structural");
    let parsed = parse_node_document(document.to_string().as_bytes(), true).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), document);
    refused_child(|v| v["contract_mode"] = json!("structural"));
    for bad in [Value::Null, json!(true), json!("observe")] {
        document["contract_mode"] = bad;
        assert!(parse_node_document(document.to_string().as_bytes(), true).is_err());
    }
}

#[test]
fn ownership_refuses_unsafe_or_repeated_paths() {
    for paths in [
        json!(["src/app/a/../b/service.py"]),
        json!(["/src/app/a/service.py"]),
        json!(["src/app/a/./service.py"]),
        json!(["src/app/a//service.py"]),
        json!(["./io/clients"]),
        json!(["io/clients/"]),
        json!(["a", "a"]),
    ] {
        refused_child(|v| v["owns"] = paths);
    }
}

#[test]
fn a_child_cannot_own_paths_outside_its_directory() {
    use crate::policy::TreeError;
    use crate::testing::{node, tree};

    for path in ["io/service.py", "other/service.py", "io/clients-old"] {
        let mut child = node("clients");
        child["owns"] = json!([path]);
        let problem = tree(&[("", node("root")), ("io/clients", child)]).expect_err(path);
        assert_eq!(
            problem,
            TreeError::Node {
                path: "io/clients/.archkeel.json".to_owned(),
                error: crate::error::invalid(format!(
                    "SM22 path {path:?} is outside the contract folder \"io/clients\". \
                     Put the contract into the folder of that code."
                )),
            }
        );
    }

    // Root holds a contract, so owning a top-level file flags the occupied destination.
    let mut top = node("clients");
    top["owns"] = json!(["entry.py"]);
    let problem = tree(&[("", node("root")), ("io/clients", top)]).expect_err("entry.py");
    assert_eq!(
        problem,
        TreeError::Node {
            path: "io/clients/.archkeel.json".to_owned(),
            error: crate::error::invalid(
                "SM22 path \"entry.py\" is outside the contract folder \"io/clients\". \
                 The repository root already has contract \".archkeel.json\" (id \"root\"); \
                 if \"entry.py\" is a file, separate owners require separate code folders."
            ),
        }
    );
}

#[test]
fn all_misplaced_contracts_are_reported_and_occupied_destinations_flagged() {
    use crate::policy::TreeError;
    use crate::testing::{node, tree};

    let mut root = node("app");
    root["owns"] = json!([]);
    let mut demo = node("demo");
    demo["owns"] = json!(["demo/__init__.py"]);
    let mut items = node("items");
    items["owns"] = json!(["demo/items.py"]);
    let mut orders = node("orders");
    orders["owns"] = json!(["demo/orders.py"]);
    let mut free = node("free");
    free["owns"] = json!(["other/free.py"]);
    let mut folder_hit = node("folder_hit");
    folder_hit["owns"] = json!(["demo"]);

    let problem = tree(&[
        ("", root),
        ("demo", demo),
        ("demo/.archkeel/items", items),
        ("demo/.archkeel/orders", orders),
        ("demo/.archkeel/free", free),
        ("demo/.archkeel/folder_hit", folder_hit),
    ])
    .expect_err("misplaced");

    let text = problem.to_string();
    assert!(
        matches!(&problem, TreeError::Node { path, .. } if path == "demo/.archkeel/folder_hit/.archkeel.json"),
        "{problem:?}"
    );
    assert!(
        text.contains("demo/.archkeel/items/.archkeel.json"),
        "{text}"
    );
    assert!(
        text.contains("demo/.archkeel/orders/.archkeel.json"),
        "{text}"
    );
    assert!(
        text.contains("demo/.archkeel/free/.archkeel.json"),
        "{text}"
    );
    assert!(
        text.contains(
            "Destination \"demo\" already has contract \"demo/.archkeel.json\" (id \"demo\")"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "parent folder \"demo\" already has contract \"demo/.archkeel.json\" (id \"demo\")"
        ),
        "{text}"
    );
    assert!(
        text.contains("separate owners require separate code folders."),
        "{text}"
    );
    assert!(
        text.contains("Put the contract into the folder of that code."),
        "{text}"
    );
}

#[test]
fn ownership_conflicts_fail_before_the_scan() {
    use crate::testing::{node, tree};
    for (a, b) in [
        ("clients/nested/api.py", "clients/nested/api.py"),
        ("clients/nested", "clients/nested"),
        ("clients", "clients/nested/api.py"),
        ("clients/nested/api.py", "clients/nested"),
    ] {
        let mut left = node("left");
        left["owns"] = json!([a]);
        let mut right = node("right");
        right["owns"] = json!([b]);
        let error = tree(&[("", left), ("clients/nested", right)])
            .expect_err("overlap")
            .to_string();
        assert!(
            error.contains("SM21") && error.contains(a) && error.contains(b),
            "{error}"
        );
    }
    let mut root = node("root");
    root["owns"] = json!(["clients"]);
    let error = tree(&[("", root), ("clients/api", node("api"))]).expect_err("implicit owner");
    assert!(error.to_string().contains("SM21"));

    let mut io = node("io");
    io["owns"] = json!(["io", "io/clients"]);
    let error = tree(&[("", io)]).expect_err("nested claims on one node");
    assert!(error.to_string().contains("SM21"));
}

#[test]
fn ownership_respects_segments_and_can_narrow_an_implicit_directory() {
    use crate::testing::{node, tree};
    let mut client = node("client");
    client["owns"] = json!(["io/client"]);
    let mut clients = node("clients");
    clients["owns"] = json!(["io/clients"]);
    tree(&[("", client), ("io/clients", clients)]).expect("distinct segments and own directory");

    let mut clients = node("clients");
    clients["owns"] = json!(["io/clients/api.py"]);
    let mut nested = node("db");
    nested["owns"] = json!(["io/clients/db/sql.py"]);
    tree(&[
        ("", node("root")),
        ("io", node("io")),
        ("io/clients", clients),
        ("io/clients/db", nested),
    ])
    .expect("an explicit claim narrows the implicit io directory");
}

/// Review of #2494 (P2): a marker-6 root that declares `uml` must serialize back, with its presence kept.
#[test]
fn a_root_with_uml_declarations_serializes_back_to_the_same_document() {
    let text = include_str!("../../../../../../fixtures/target-uml/.archkeel.json");
    let node = parse_node_document(text.as_bytes(), true).expect("the root reads");
    let written = serde_json::to_value(&node).expect("the root serializes");
    let read: Value = serde_json::from_str(text).expect("json");
    assert_eq!(written["declarations"]["uml"], read["declarations"]["uml"]);
    let again =
        parse_node_document(written.to_string().as_bytes(), true).expect("the written root reads");
    assert_eq!(serde_json::to_value(&again).unwrap(), written);
}

/// Review of #2487 (P2): serde accepts a struct as an array. A record of the grammar is an object; an array in its
/// place is refused with a named error, at every depth.
#[test]
fn a_record_given_as_an_array_is_refused_at_every_depth() {
    let positional = [
        // a signature as [parameters, returns]
        |v: &mut Value| {
            v["provides"][0]["operations"][0]["signature"] = json!([[], "Outcome"]);
        },
        // a parameter as [name, type, omittable]
        |v: &mut Value| {
            v["provides"][0]["operations"][0]["signature"]["parameters"][0] =
                json!(["parts", "text", true]);
        },
        // an operation as [name]
        |v: &mut Value| {
            v["provides"][0]["operations"][0] = json!(["decide_system"]);
        },
        // a field of a record type as [name, type]
        |v: &mut Value| {
            v["types"][0]["fields"][0] = json!(["status", "text"]);
        },
    ];
    for (index, edit) in positional.into_iter().enumerate() {
        let error = refused_child(edit);
        assert!(
            error.message.contains("must be an object"),
            "case {index}: {error:?}"
        );
    }
    let mut root = root();
    root["scan"] = json!(["rust", ["native"], ""]);
    let error =
        parse_node_document(root.to_string().as_bytes(), true).expect_err("a positional scan");
    assert!(error.message.contains("must be an object"), "{error:?}");
}

/// Replaces the `NodePresence` guarantee of marker-5 (missing, null, value) for marker-6. A field with a minimum of
/// one item refuses `[]` (absence is how it says "none"); a field that allows `[]` keeps it distinct from absence
/// through a read and a write; a null is refused for every optional field.
#[test]
fn absent_and_empty_stay_distinct_and_null_is_refused() {
    let (keeps_empty, refuses_empty) = (
        [
            "forbidden_responsibilities",
            "provides",
            "types",
            "requires",
            "owns",
        ]
        .as_slice(),
        ["modules"].as_slice(),
    );
    for field in keeps_empty.iter().chain(refuses_empty) {
        let mut absent = child();
        absent.as_object_mut().unwrap().remove(*field);
        let written = serde_json::to_value(read_child(&absent).unwrap()).unwrap();
        assert!(
            written.get(*field).is_none(),
            "{field}: absent stays absent"
        );
        let mut empty = absent.clone();
        empty[*field] = json!([]);
        if keeps_empty.contains(field) {
            let written = serde_json::to_value(read_child(&empty).unwrap()).unwrap();
            assert_eq!(written[*field], json!([]), "{field}: empty stays empty");
        } else {
            assert!(read_child(&empty).is_err(), "{field}: empty is refused");
        }
        let mut null = absent;
        null[*field] = Value::Null;
        assert!(read_child(&null).is_err(), "{field}: null is refused");
    }
    // A grant needs its `through`: absent is refused, empty is a type-only grant.
    let mut grant = child();
    grant["requires"][0]
        .as_object_mut()
        .unwrap()
        .remove("through");
    assert!(read_child(&grant).is_err());
    grant["requires"][0]["through"] = json!([]);
    assert!(read_child(&grant).is_ok());
}
