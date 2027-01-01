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
        (stale["outcome"].as_str(), stale["cause"].as_str()),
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
    assert_eq!(invalid["cause"], "invalid", "{invalid}");
    let unsafe_path = edit(
        &root.0,
        &current,
        json!({"op": "add_component", "directory": "../outside", "id": "x", "responsibilities": []}),
    );
    assert_eq!(unsafe_path["cause"], "unsafe", "{unsafe_path}");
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

/// Two edits that start together from the same revision.
fn two_writers(root: &Path, first: &str) -> (Value, Value) {
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let run = |text: &'static str| {
            let barrier = &barrier;
            scope.spawn(move || {
                barrier.wait();
                let op = json!({"op": "add_responsibility", "component": "eval", "text": text});
                edit(root, first, op)
            })
        };
        let (a, b) = (run("Writer one."), run("Writer two."));
        (a.join().unwrap(), b.join().unwrap())
    })
}

#[test]
fn two_edits_from_one_revision_apply_exactly_once_and_the_other_is_stale() {
    for round in 0..5 {
        let root = repository(&format!("race-{round}"));
        let first = revision(&root.0);
        let (one, two) = two_writers(&root.0, &first);
        let outcomes = [
            one["outcome"].as_str().unwrap_or(""),
            two["outcome"].as_str().unwrap_or(""),
        ];
        let kinds = [
            one["cause"].as_str().unwrap_or(""),
            two["cause"].as_str().unwrap_or(""),
        ];
        assert_eq!(
            outcomes.iter().filter(|word| **word == "applied").count(),
            1,
            "{one} {two}"
        );
        assert_eq!(
            kinds.iter().filter(|word| **word == "stale").count(),
            1,
            "{one} {two}"
        );
        let text = fs::read_to_string(root.0.join("eval/.archkeel.json")).unwrap();
        assert_eq!(text.matches("Writer ").count(), 1, "{text}");
    }
}

fn tree_files(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let name = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                found.push((name, fs::read(&path).unwrap()));
            }
        }
    }
    found.sort();
    found
}

#[test]
fn an_edit_creates_no_lock_file_and_changes_exactly_one_file_of_the_whole_tree() {
    let root = repository("one-file");
    let before = revision(&root.0);
    let files_before = tree_files(&root.0);
    let done = edit(
        &root.0,
        &before,
        json!({"op": "add_responsibility", "component": "eval", "text": "One."}),
    );
    assert_eq!(done["outcome"], "applied", "{done}");
    let files_after = tree_files(&root.0);
    let names = |files: &[(String, Vec<u8>)]| {
        files
            .iter()
            .map(|(name, _)| name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(&files_after),
        names(&files_before),
        "no file is created, no lock file"
    );
    let changed: Vec<_> = files_after
        .iter()
        .zip(&files_before)
        .filter(|(a, b)| a.1 != b.1)
        .map(|(a, _)| a.0.clone())
        .collect();
    assert_eq!(changed, ["eval/.archkeel.json"]);
    let read = ask(&root.0, "contract_v2", json!({}));
    assert_eq!(read["document_revision"], done["revision"]);
}

#[test]
fn init_contract_creates_the_root_through_the_request_and_never_overwrites_it() {
    let root = std::env::temp_dir().join(format!("archkeel-edit-init-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let root = Folder(fs::canonicalize(root).unwrap());
    let init =
        json!({"op": "init_contract", "id": "system", "responsibilities": ["Own the system."]});
    let done = edit(&root.0, "none", init.clone());
    assert_eq!(done["outcome"], "applied", "{done}");
    assert_eq!(done["files"], json!([".archkeel.json"]));
    let files = tree_files(&root.0);
    assert_eq!(
        files
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        [".archkeel.json"]
    );
    assert_eq!(done["revision"], revision(&root.0).as_str());
    let second = edit(&root.0, "none", init);
    assert_eq!(
        (second["outcome"].as_str(), second["cause"].as_str()),
        (Some("refused"), Some("exists")),
        "{second}"
    );
    assert_eq!(
        tree_files(&root.0),
        files,
        "the Contract is not overwritten"
    );
}

fn init_git(root: &Path) {
    let git = if cfg!(windows) {
        "C:/Program Files/Git/cmd/git.exe"
    } else {
        "/usr/bin/git"
    };
    assert!(std::process::Command::new(git)
        .args(["init", "-q"])
        .current_dir(root)
        .status()
        .unwrap()
        .success());
}

#[test]
fn an_ignored_existing_component_node_is_not_overwritten() {
    let root = repository("ignored-existing");
    let hidden = root.0.join("component/.archkeel.json");
    fs::create_dir_all(hidden.parent().unwrap()).unwrap();
    let original = node("existing-ignored").to_string();
    fs::write(&hidden, &original).unwrap();
    fs::write(root.0.join(".gitignore"), "component/\n").unwrap();
    init_git(&root.0);

    let first = revision(&root.0);
    let refused = edit(
        &root.0,
        &first,
        json!({"op": "add_component", "directory": "component", "id": "replacement",
        "responsibilities": ["Must not overwrite."]}),
    );
    assert_eq!(
        (refused["outcome"].as_str(), refused["cause"].as_str()),
        (Some("refused"), Some("exists")),
        "{refused}"
    );
    assert_eq!(fs::read_to_string(&hidden).unwrap(), original);
    assert_eq!(revision(&root.0), first);
}

#[test]
fn an_ignored_directory_refuses_new_component_before_writing() {
    let root = repository("ignored-new");
    fs::write(root.0.join(".gitignore"), "native/\n").unwrap();
    init_git(&root.0);

    let first = revision(&root.0);
    let refused = edit(
        &root.0,
        &first,
        json!({"op": "add_component", "directory": "native/core", "id": "core",
        "responsibilities": ["Must not be created hidden."]}),
    );
    assert_eq!(refused["outcome"], "refused", "{refused}");
    assert!(!root.0.join("native/core/.archkeel.json").exists());
    assert_eq!(revision(&root.0), first);
}
