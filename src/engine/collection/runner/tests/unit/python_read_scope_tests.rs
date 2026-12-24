// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The read scope of the Python collector (#3013).

use archkeel_facts::request::Request;
use archkeel_source::ReadScope;

use super::navigation::navigate;
use super::*;

// #3013: the Python collector reads only the read scope. With every file listed, the reply equals the
// reply of the whole tree. An unlisted file is not read, also when a listed file imports it.
#[test]
fn the_python_collector_reads_only_the_listed_files() {
    let files = [
        ("src/app/__init__.py", ""),
        ("src/app/api.py", "def send():\n    return 1\n"),
        (
            "src/app/client.py",
            "from app.api import send\ndef run(): return send()\n",
        ),
    ];
    let tree = Tree::new(&files);
    let request: Request = serde_json::from_str(&request(&tree)).unwrap();
    let reply = |listed: &[&str]| {
        let paths = listed.iter().map(|path| (*path).to_owned()).collect();
        navigate(&request, ReadScope::Inventory(std::sync::Arc::new(paths))).0
    };
    let whole = navigate(&request, ReadScope::Whole).0;
    let all: Vec<_> = files.iter().map(|(path, _)| *path).collect();
    assert_eq!(
        serde_json::to_value(reply(&all)).unwrap(),
        serde_json::to_value(whole).unwrap()
    );
    let without_api = reply(&["src/app/__init__.py", "src/app/client.py"]);
    let read: Vec<_> = without_api
        .facts
        .files
        .iter()
        .map(|file| file.rel_path.as_str())
        .collect();
    assert!(!read.contains(&"src/app/api.py"), "{read:?}");
    assert!(read.contains(&"src/app/client.py"), "{read:?}");
}

// D1, case B: a listed link to a file inside the repository that the inventory does not list is not
// read. The link is a dangling module file, as on main for a missing target: a gap names it.
#[cfg(unix)]
#[test]
fn a_listed_link_to_an_unlisted_file_is_a_gap_that_names_the_link() {
    let tree = Tree::new(&[
        ("src/app/__init__.py", ""),
        ("src/app/client.py", "VALUE = 1\n"),
        ("gen/secret.py", "VALUE = 2\n"),
    ]);
    std::os::unix::fs::symlink("../../gen/secret.py", tree.root.join("src/app/linked.py")).unwrap();
    let request: Request = serde_json::from_str(&request(&tree)).unwrap();
    let listed = [
        "src/app/__init__.py",
        "src/app/client.py",
        "src/app/linked.py",
    ];
    let scope = ReadScope::Inventory(std::sync::Arc::new(listed.map(str::to_owned).into()));
    let reply = navigate(&request, scope).0;
    let read: Vec<_> = reply
        .facts
        .files
        .iter()
        .map(|file| file.rel_path.as_str())
        .collect();
    assert!(!read.contains(&"src/app/linked.py"), "{read:?}");
    let gaps = serde_json::to_string(&reply.facts.coverage).unwrap();
    assert!(
        gaps.contains(r#""title":"src/app/linked.py:1 could not be analyzed","subjects":["src/app/linked.py"]"#),
        "{gaps}"
    );
    assert!(!gaps.contains("outside the Git inventory"), "{gaps}");
}
