// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// The compiler artifact receipt binds a conditional source file to its module.

use crate::type_reach::bind_artifact_source;
use crate::type_reach_facts::Facts;
use serde_json::json;

fn artifact(root: &str, modules: &[(&str, &str)], files: &[&str], test: bool) -> String {
    let build = json!({
        "k": "build", "test": test, "artifact_sources": [root, modules],
        "files": files.iter().map(|path| [*path, "hash"]).collect::<Vec<_>>(),
    });
    format!("{build}\n{{\"k\":\"str\",\"v\":[]}}\n")
}

#[test]
fn a_test_or_another_target_does_not_prove_the_product_source_is_absent() {
    let root = "src/main.rs";
    let file = "src/conditional.rs";
    let source = "native.app.conditional";
    let mut active = Facts::empty();
    active
        .absorb(&artifact(
            root,
            &[("conditional", file)],
            &[root, file],
            false,
        ))
        .unwrap();
    let mut unread = Facts::empty();
    unread.absorb(&artifact(root, &[], &[root], true)).unwrap();
    unread
        .absorb(&artifact("src/lib.rs", &[], &["src/lib.rs"], false))
        .unwrap();
    let mut other_owner = Facts::empty();
    other_owner
        .absorb(&artifact(root, &[], &[root], false))
        .unwrap();
    other_owner
        .absorb(&artifact(
            "src/lib.rs",
            &[("alias", file)],
            &["src/lib.rs", file],
            false,
        ))
        .unwrap();
    let mut read = Facts::empty();
    read.absorb(&artifact(root, &[], &[root], false)).unwrap();
    let mut generated = Facts::empty();
    generated
        .absorb(&artifact(
            root,
            &[("conditional", "/out/generated.rs")],
            &[root, "/out/generated.rs"],
            false,
        ))
        .unwrap();
    let mut matrix = [active, unread, other_owner, read, generated];
    bind_artifact_source(&mut matrix, source, root, "conditional", file);
    assert_eq!(
        matrix.map(|facts| facts.inactive_sources.contains(source)),
        [false, false, false, true, false]
    );
}
