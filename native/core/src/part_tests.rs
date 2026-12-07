// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use serde_json::{json, Value};

use std::collections::BTreeMap;

use archkeel_contract::policy::{ReadFailure, TreeReader};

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
        let found: std::collections::BTreeSet<String> = self
            .0
            .keys()
            .filter_map(|file| file.strip_suffix("/.archkeel.json"))
            .filter_map(|path| path.strip_prefix(&prefix))
            .filter_map(|rest| rest.split('/').next())
            .map(|name| format!("{prefix}{name}"))
            .collect();
        Ok(found.into_iter().collect())
    }
}

fn node(id: &str) -> Value {
    json!({"schema": "archkeel-contract-6", "id": id, "responsibilities": ["Own its directory."]})
}

fn toml(namespace: &str) -> Vec<u8> {
    format!("[scan]\nroots = [\".\"]\nnamespace = \"{namespace}\"\ncontract = \".archkeel.json\"\n")
        .into_bytes()
}

/// A system of two parts, `alpha` (namespace `a`) and `beta` (`b`), and a documentation component with no
/// configuration. The root holds the rules: one for each part, a cross-part one and one with no subject.
fn system(rules: Vec<Value>) -> Repo {
    let rule = |id: &str, kind: &str, fields: Value| {
        let mut item = json!({"id": id, "kind": kind, "rationale": "Keep it.", "provenance": ["docs/a.md"], "decided_by": "architect"});
        for (key, value) in fields.as_object().into_iter().flatten() {
            item[key] = value.clone();
        }
        item
    };
    let mut root = node("system");
    root["rules"] = json!(if rules.is_empty() {
        vec![
            rule("IN-ALPHA", "complete_assignment", json!({"source": "a"})),
            rule("IN-BETA", "complete_assignment", json!({"source": "b"})),
            rule(
                "ACROSS",
                "forbidden_dependency",
                json!({"source": "a", "target": "b", "include_type_checking": true}),
            ),
            rule("NO-SUBJECT", "complete_requires", json!({})),
        ]
    } else {
        rules
            .iter()
            .map(|r| {
                rule(
                    r["id"].as_str().unwrap(),
                    r["kind"].as_str().unwrap(),
                    r.clone(),
                )
            })
            .collect()
    });
    let mut repo = Repo::default();
    for (dir, value) in [
        ("", root),
        ("alpha", node("alpha")),
        ("beta", node("beta")),
        ("docs", node("docs")),
    ] {
        let file = if dir.is_empty() {
            ".archkeel.json".to_owned()
        } else {
            format!("{dir}/.archkeel.json")
        };
        repo.0.insert(file, value.to_string().into_bytes());
    }
    repo.0.insert("alpha/archkeel.toml".to_owned(), toml("a"));
    repo.0.insert("beta/archkeel.toml".to_owned(), toml("b"));
    repo
}

fn rule_ids(usable: &crate::contract::Usable) -> Vec<String> {
    usable
        .root
        .rules()
        .iter()
        .map(|rule| archkeel_contract::head_of(rule).id().as_text().to_owned())
        .collect()
}

fn component_ids(usable: &crate::contract::Usable) -> Vec<String> {
    usable
        .root
        .components()
        .iter()
        .map(|c| c.id().as_text().to_owned())
        .collect()
}

/// The ids of every part of the tree.
fn part_ids(repo: &Repo) -> Vec<String> {
    let tree = archkeel_contract::policy::assemble_directory_tree(repo).unwrap();
    super::parts_of(&tree, repo)
        .unwrap()
        .into_iter()
        .map(|part| part.id)
        .collect()
}

#[test]
fn a_part_is_a_component_whose_directory_holds_a_configuration() {
    let repo = system(Vec::new());
    assert_eq!(part_ids(&repo), ["alpha", "beta"]);
}

#[test]
fn a_part_scan_reads_the_whole_tree_and_places_no_rule() {
    let repo = system(Vec::new());
    for dir in ["alpha", "beta", ""] {
        let usable = crate::contract::directory_tree(&repo, dir).unwrap();
        // Every component and every rule stays: Eval reads UNKNOWN where the evidence of the roots does not reach.
        assert_eq!(component_ids(&usable).len(), 4, "{dir}");
        assert_eq!(
            rule_ids(&usable),
            ["IN-ALPHA", "IN-BETA", "ACROSS", "NO-SUBJECT"],
            "{dir}"
        );
    }
}

#[test]
fn a_configuration_in_a_directory_that_is_no_part_is_refused_by_name() {
    let repo = system(Vec::new());
    for dir in ["docs", "nowhere"] {
        let why = crate::contract::directory_tree(&repo, dir).err().unwrap();
        assert!(
            why.contains(&format!("in {dir} belongs to no part")),
            "{why}"
        );
    }
}
