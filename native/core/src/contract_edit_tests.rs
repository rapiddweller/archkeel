// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! S4 through the real request: `contract_v2` gives the revision, `contract_edit` changes the files of a real
//! directory through the repository boundary.

use super::{tests::request, COLLECTION_STARTS};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn node(id: &str) -> Value {
    json!({"schema": "archkeel-contract-6", "id": id, "responsibilities": ["Own its directory."]})
}

fn repository(name: &str) -> Folder {
    let root = std::env::temp_dir().join(format!("archkeel-edit-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("eval")).unwrap();
    fs::write(root.join(".archkeel.json"), node("app").to_string()).unwrap();
    let mut eval = node("eval");
    eval["provides"] = json!([{"id": "verdicts", "operations": [{"name": "decide", "binding": "archkeel_eval:decide"}]}]);
    fs::write(root.join("eval/.archkeel.json"), eval.to_string()).unwrap();
    Folder(fs::canonicalize(root).unwrap())
}

fn ask(root: &Path, mode: &str, extra: Value) -> Value {
    let mut request = request(root);
    request["mode"] = json!(mode);
    if let (Some(target), Some(source)) = (request.as_object_mut(), extra.as_object()) {
        target.extend(source.clone());
    }
    let before = COLLECTION_STARTS.get();
    let mut out = Vec::new();
    let (code, message) = crate::write_scan(request.to_string().as_bytes(), &mut out);
    assert_eq!(code, 0, "{message:?}");
    assert_eq!(COLLECTION_STARTS.get(), before);
    serde_json::from_slice(&out).unwrap()
}

fn revision(root: &Path) -> String {
    ask(root, "contract_v2", json!({}))["document_revision"]
        .as_str()
        .expect("a document revision")
        .to_owned()
}

fn edit(root: &Path, expected: &str, edit: Value) -> Value {
    ask(
        root,
        "contract_edit",
        json!({"expected_revision": expected, "edit": edit}),
    )
}

fn snapshot(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    for file in ["", "eval", "native/core"] {
        let path = root.join(file).join(".archkeel.json");
        if let Ok(bytes) = fs::read(&path) {
            files.push((file.to_owned(), bytes));
        }
    }
    files
}

#[test]
fn an_applied_edit_changes_the_file_and_the_revision_the_next_read_gives() {
    let root = repository("apply");
    let first = revision(&root.0);
    let done = edit(
        &root.0,
        &first,
        json!({"op": "add_component", "directory": "native/core", "id": "core",
        "responsibilities": ["Start the process."]}),
    );
    assert_eq!(done["outcome"], "applied", "{done}");
    assert_eq!(done["files"], json!(["native/core/.archkeel.json"]));
    assert_ne!(done["revision"], json!(first));
    assert_eq!(done["revision"], json!(revision(&root.0)));
    assert!(
        fs::read_to_string(root.0.join("native/core/.archkeel.json"))
            .unwrap()
            .contains("\"core\"")
    );
}

#[test]
fn a_stale_an_invalid_and_an_unsafe_edit_leave_the_files_as_they_were() {
    let root = repository("refuse");
    let first = revision(&root.0);
    let before = snapshot(&root.0);
    edit(
        &root.0,
        &first,
        json!({"op": "add_responsibility", "component": "eval", "text": "One."}),
    );
    let moved = snapshot(&root.0);
    let stale = edit(
        &root.0,
        &first,
        json!({"op": "add_responsibility", "component": "eval", "text": "Two."}),
    );
    assert_eq!(
        (stale["outcome"].as_str(), stale["kind"].as_str()),
        (Some("refused"), Some("stale")),
        "{stale}"
    );
    assert_eq!(snapshot(&root.0), moved);
    assert_ne!(moved, before);
    let current = revision(&root.0);
    let invalid = edit(
        &root.0,
        &current,
        json!({"op": "add_grant", "component": "app",
        "grant": {"component": "eval", "rationale": "Ask.", "through": ["verdicts.ghost"]}}),
    );
    assert_eq!(invalid["kind"], "invalid", "{invalid}");
    let unsafe_path = edit(
        &root.0,
        &current,
        json!({"op": "add_component", "directory": "../outside", "id": "x", "responsibilities": []}),
    );
    assert_eq!(unsafe_path["kind"], "unsafe", "{unsafe_path}");
    assert_eq!(snapshot(&root.0), moved);
    assert_eq!(revision(&root.0), current);
}

#[cfg(unix)]
#[test]
fn a_link_in_the_repository_is_not_followed_by_a_write() {
    let root = repository("link");
    let outside =
        std::env::temp_dir().join(format!("archkeel-edit-outside-{}", std::process::id()));
    fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, root.0.join("native")).unwrap();
    let current = revision(&root.0);
    let refused = edit(
        &root.0,
        &current,
        json!({"op": "add_component", "directory": "native/core", "id": "core", "responsibilities": []}),
    );
    let written = outside.join("core/.archkeel.json").exists();
    let _ = fs::remove_dir_all(&outside);
    assert!(!written, "the write followed the link");
    assert_eq!(refused["outcome"], "refused", "{refused}");
}
