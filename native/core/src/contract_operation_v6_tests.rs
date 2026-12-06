// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The real marker-6 example (`map-page`, review branch `docs/review/contract-minimal`) through the Core contract operation.

use super::{tests::request, COLLECTION_STARTS};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

const MAP_PAGE: &str = include_str!("v6_fixtures/map_page.json");

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn repository(name: &str, documents: &Value) -> Folder {
    let root = std::env::temp_dir().join(format!("archkeel-v6-{name}-{}", std::process::id()));
    for (dir, document) in documents.as_object().unwrap() {
        let at = root.join(dir);
        fs::create_dir_all(&at).unwrap();
        fs::write(at.join(".archkeel.json"), document.to_string()).unwrap();
    }
    Folder(fs::canonicalize(root).unwrap())
}

fn read(root: &Folder) -> Value {
    let mut request = request(&root.0);
    request["mode"] = json!("contract_v2");
    let before = COLLECTION_STARTS.get();
    let mut out = Vec::new();
    let (code, message) = crate::write_scan(request.to_string().as_bytes(), &mut out);
    assert_eq!(code, 0, "{message:?}");
    assert_eq!(COLLECTION_STARTS.get(), before);
    let response: Value = serde_json::from_slice(&out).unwrap();
    assert!(response.get("verdict").is_none());
    response
}

fn contract(response: &Value) -> &Value {
    response.get("contract_result").unwrap_or(response)
}

#[test]
fn the_real_example_reaches_the_result_as_the_documents_it_was_read_from() {
    let fixture: Value = serde_json::from_str(MAP_PAGE).unwrap();
    let root = repository("map-page", &fixture);
    let response = read(&root);
    let result = contract(&response);
    assert_eq!(result["outcome"], "completed", "{result}");
    assert_eq!(result["contract_schema"], "archkeel-contract-6");
    assert_eq!(
        result["nodes"],
        Value::Null,
        "the lossy projection is not exported"
    );
    for (dir, document) in fixture.as_object().unwrap() {
        let file = if dir.is_empty() {
            ".archkeel.json".to_owned()
        } else {
            format!("{dir}/.archkeel.json")
        };
        assert_eq!(&result["documents"][&file], document, "{file}");
    }
    let api = &result["documents"]["studio/src/studio-api/.archkeel.json"];
    let operation = &api["provides"][0]["operations"][0];
    assert_eq!(operation["async"], true);
    assert_eq!(
        operation["signature"]["returns"],
        "studio-model.MapResponse"
    );
    assert_eq!(
        operation["signature"]["parameters"][2]["type"]["optional"],
        "text"
    );
    assert_eq!(operation["errors"][0], "Error");
    let model = &result["documents"]["studio/src/studio-model/.archkeel.json"];
    assert_eq!(model["types"][0]["fields"][0]["name"], "snapshot");
    let workspace = &result["documents"]["studio/src/app/.archkeel.json"];
    assert_eq!(workspace["requires"][0]["obligation"], "required");
    assert_eq!(workspace["requires"][1]["uses"][0]["type"], "MapResponse");
}

#[test]
fn what_no_check_reads_is_named_as_a_hold_so_no_pass_can_rest_on_it() {
    let root = repository("holds", &serde_json::from_str::<Value>(MAP_PAGE).unwrap());
    let response = read(&root);
    let holds = contract(&response)["holds"].as_array().unwrap().clone();
    let has = |capability: &str, component: &str, item: &str| {
        holds.iter().any(|hold| {
            hold["capability"] == capability
                && hold["component"] == component
                && hold["item"] == item
        })
    };
    assert!(
        has("X9 obligation", "workspace", "requires studio-api"),
        "{holds:?}"
    );
    assert!(
        has("S8 signature conformity", "studio-api", "map.fetchMapPage"),
        "{holds:?}"
    );
    assert!(
        has("S8 member conformity", "studio-model", "MapResponse"),
        "{holds:?}"
    );
    assert!(
        has("S8 member conformity", "workspace", "uses of studio-model"),
        "{holds:?}"
    );
}
