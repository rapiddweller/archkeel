// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Marker-6 assembly (S2a): the valid tree and one negative control for each semantic rule.

use super::*;
use crate::node6_parse::NODE6_SCHEMA;
use serde_json::{json, Value};

#[derive(Default)]
struct Repo(BTreeMap<String, Vec<u8>>);

impl TreeReader for Repo {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
        Ok(self.0.get(path).cloned())
    }

    fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        Ok(self
            .0
            .keys()
            .filter_map(|file| file.strip_suffix("/.archkeel.json"))
            .filter(|path| {
                path.strip_prefix(&prefix)
                    .is_some_and(|rest| !rest.contains('/'))
            })
            .map(str::to_owned)
            .collect())
    }
}

fn node(id: &str) -> Value {
    json!({"schema": NODE6_SCHEMA, "id": id, "responsibilities": ["Own its directory."]})
}

fn provider(binding: Option<&str>) -> Value {
    let mut operation = json!({"name": "decide"});
    if let Some(binding) = binding {
        operation["binding"] = json!(binding);
    }
    let mut eval = node("eval");
    eval["provides"] = json!([{"id": "verdicts", "operations": [operation]}]);
    eval
}

fn consumer(through: &[&str]) -> Value {
    let mut core = node("core");
    core["requires"] =
        json!([{"component": "eval", "rationale": "Core asks Eval.", "through": through}]);
    core
}

fn repo(root: Value, children: &[(&str, Value)]) -> Repo {
    let mut repo = Repo::default();
    repo.0
        .insert(NODE_FILE.to_owned(), root.to_string().into_bytes());
    for (dir, value) in children {
        repo.0
            .insert(format!("{dir}/{NODE_FILE}"), value.to_string().into_bytes());
    }
    repo
}

fn refusal(root: Value, children: &[(&str, Value)]) -> String {
    match assemble_directory_tree(&repo(root, children)) {
        Err(error) => error.to_string(),
        Ok(_) => "assembled".to_owned(),
    }
}

#[test]
fn a_valid_v6_tree_gives_core_the_binding_of_the_operation_it_may_call() {
    let tree = assemble_directory_tree(&repo(
        consumer(&["verdicts.decide"]),
        &[("eval", provider(Some("archkeel_eval:decide")))],
    ))
    .unwrap();
    let documents = tree.directory_nodes().as_ref().unwrap();
    let grants = documents[NODE_FILE]
        .component()
        .requires()
        .as_ref()
        .unwrap();
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].through()[0].as_text(), "archkeel_eval:decide");
}

#[test]
fn an_empty_through_permits_nothing() {
    let tree = assemble_directory_tree(&repo(
        consumer(&[]),
        &[("eval", provider(Some("archkeel_eval:decide")))],
    ))
    .unwrap();
    let documents = tree.directory_nodes().as_ref().unwrap();
    assert_eq!(documents[NODE_FILE].component().requires(), &None);
}

#[test]
fn sm3_a_through_that_the_provider_does_not_declare_is_refused() {
    let text = refusal(
        consumer(&["verdicts.ghost"]),
        &[("eval", provider(Some("archkeel_eval:decide")))],
    );
    assert!(text.contains("SM3"), "{text}");
}

#[test]
fn sm2_a_grant_to_an_undeclared_component_is_refused() {
    let text = refusal(consumer(&["verdicts.decide"]), &[]);
    assert!(text.contains("SM2"), "{text}");
}

#[test]
fn sm2_a_second_grant_for_the_same_provider_is_refused() {
    let mut core = consumer(&["verdicts.decide"]);
    core["requires"] = json!([
        {"component": "eval", "rationale": "One.", "through": ["verdicts.decide"]},
        {"component": "eval", "rationale": "Two.", "through": ["verdicts.decide"]}
    ]);
    let text = refusal(core, &[("eval", provider(Some("archkeel_eval:decide")))]);
    assert!(text.contains("SM2"), "{text}");
}

#[test]
fn sm1_a_repeated_interface_name_is_refused() {
    let mut eval = provider(Some("archkeel_eval:decide"));
    let interface = eval["provides"][0].clone();
    eval["provides"] = json!([interface.clone(), interface]);
    let text = refusal(node("core"), &[("eval", eval)]);
    assert!(text.contains("SM1"), "{text}");
}

#[test]
fn m0_an_operation_without_a_binding_cannot_be_granted() {
    let text = refusal(consumer(&["verdicts.decide"]), &[("eval", provider(None))]);
    assert!(text.contains("SM14"), "{text}");
}

#[test]
fn a_marker_5_node_in_the_same_tree_still_reads() {
    let flat = json!({"schema": crate::NODE_SCHEMA, "id": "eval", "responsibilities": ["Own it."], "forbidden_responsibilities": []});
    assert!(assemble_directory_tree(&repo(node("core"), &[("eval", flat)])).is_ok());
}
