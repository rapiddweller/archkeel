// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Test support (feature `test-support`, never a default feature, enabled only by the dev-dependencies of the test
//! crates): a marker-6 directory tree built in memory from node values. One builder for every Rust test crate.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};

use crate::policy::{assemble_directory_tree, ContractTree, ReadFailure, TreeError, TreeReader};

/// The number of contract tree assemblies on this test thread.
#[cfg(feature = "test-parse-count")]
pub fn parse_count() -> usize {
    crate::contract::parse_count()
}

/// A repository of node files held in memory, by repository-relative path.
#[derive(Default)]
pub struct Repo(pub BTreeMap<String, Vec<u8>>);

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
        let children: BTreeSet<String> = self
            .0
            .keys()
            .filter_map(|file| file.strip_suffix("/.archkeel.json"))
            .filter_map(|path| path.strip_prefix(&prefix))
            .filter_map(|rest| rest.split('/').next())
            .map(|name| format!("{prefix}{name}"))
            .collect();
        Ok(children.into_iter().collect())
    }
}

/// A node with the schema marker, an id and one responsibility.
pub fn node(id: &str) -> Value {
    json!({"schema": "archkeel-contract-6", "id": id, "responsibilities": ["Own its directory."]})
}

/// The repository of the nodes `(directory, node)`; the root node has the directory `""`.
pub fn repo(nodes: &[(&str, Value)]) -> Repo {
    let mut repo = Repo::default();
    for (dir, value) in nodes {
        let file = if dir.is_empty() {
            ".archkeel.json".to_owned()
        } else {
            format!("{dir}/.archkeel.json")
        };
        repo.0.insert(file, value.to_string().into_bytes());
    }
    repo
}

/// The tree that the nodes form.
///
/// # Errors
/// The tree is refused as a scan would refuse it.
pub fn tree(nodes: &[(&str, Value)]) -> Result<ContractTree, TreeError> {
    assemble_directory_tree(&repo(nodes))
}

// The H-typescript shop as a marker-6 tree: the directories own, the grants permit (AD-3405). The frozen reply
// of `fixtures/H-typescript` is TypeScript with the scan root `src` and the namespace `shop`.

/// The root node of the shop: it grants every crossing by the rule `complete_requires` and owns what no child owns.
pub fn root() -> Value {
    let mut root = node("shop");
    root["rules"] = json!([{"id": "REQ", "kind": "complete_requires", "rationale": "Use only where granted.",
        "provenance": ["docs/a.md"], "decided_by": "architect"},
        {"id": "ASSIGN", "kind": "complete_assignment", "source": "shop", "rationale": "Every module has an owner.",
        "provenance": ["docs/a.md"], "decided_by": "architect"}]);
    root
}

/// A module of `domain` that `data` and `presentation` use.
pub const REPO: &str = "shop.src.domain.repository_x2e_ts";
/// A module of `domain` that `presentation` uses.
pub const INDEX: &str = "shop.src.domain.index_x2e_ts";
/// The module that `data` publishes.
pub const LOCAL: &str = "shop.src.data.local_x2e_ts";
/// The module that `presentation` publishes.
pub const PAGE: &str = "shop.src.presentation.page_x2e_ts";

/// A component that publishes whole modules (the TypeScript form: the frozen reply is TypeScript).
pub fn publishing(id: &str, modules: &[&str]) -> Value {
    let mut item = node(id);
    item["modules"] = json!(modules);
    item
}

/// A grant of the modules of a component, with the reason.
pub fn module_grant(component: &str, modules: &[&str]) -> Value {
    json!({"component": component, "rationale": "Use it.", "through": [], "modules": modules})
}

/// Every crossing of the reply has a grant to a published module.
pub fn authorized() -> Vec<(&'static str, Value)> {
    let mut data = publishing("data", &[LOCAL]);
    data["requires"] = json!([module_grant("domain", &[REPO])]);
    let mut presentation = publishing("presentation", &[PAGE]);
    presentation["requires"] = json!([module_grant("domain", &[INDEX, REPO])]);
    let mut root = root();
    root["requires"] = json!([
        module_grant("data", &[LOCAL]),
        module_grant("presentation", &[PAGE])
    ]);
    vec![
        ("", root),
        ("src/domain", publishing("domain", &[REPO, INDEX])),
        ("src/data", data),
        ("src/presentation", presentation),
    ]
}

/// The same crossings granted through operations with bindings: the frozen reply carries no symbol
/// evidence for the modules, so the publication of an item is not decided.
pub fn by_operation() -> Vec<(&'static str, Value)> {
    let op = |id: &str, name: &str, binding: &str| {
        let mut item = node(id);
        item["provides"] =
            json!([{"id": "ports", "operations": [{"name": name, "binding": binding}]}]);
        item
    };
    let grant = |component: &str, operation: &str| json!({"component": component, "rationale": "Use it.", "through": [format!("ports.{operation}")]});
    let mut data = op("data", "run_local", &format!("{LOCAL}:local"));
    data["requires"] = json!([grant("domain", "use_repo")]);
    let mut presentation = op("presentation", "show", &format!("{PAGE}:page"));
    presentation["requires"] = json!([grant("domain", "use_index")]);
    let mut root = root();
    root["requires"] = json!([grant("data", "run_local"), grant("presentation", "show")]);
    let mut domain = op("domain", "use_repo", &format!("{REPO}:OrderRepository"));
    domain["provides"][0]["operations"] = json!([
        {"name": "use_repo", "binding": format!("{REPO}:OrderRepository")},
        {"name": "use_index", "binding": format!("{INDEX}:OrderRepository")}
    ]);
    vec![
        ("", root),
        ("src/domain", domain),
        ("src/data", data),
        ("src/presentation", presentation),
    ]
}

/// A shop rule by its id, as the H-typescript contract names it: `REQUIRES`, `ASSIGNMENT`, `LAYOUT`,
/// `COMPONENT-CYCLES`, `MODULE-CYCLES`, `DOMAIN-NO-DATA`, `DATA-PEERS`, `EXTERNAL-COMPLETE` and `EXTERNAL-SHOP`.
///
/// `None` when the shop has no rule of this id.
pub fn shop_rule(id: &str) -> Option<Value> {
    let because = "Keep the shop dependency boundary explicit.";
    let common = |mut rule: Value| {
        rule["id"] = json!(id);
        rule["rationale"] = json!(because);
        rule["provenance"] = json!(["docs/architecture/shop.md"]);
        rule["decided_by"] = json!("architect");
        rule
    };
    let rule = match id {
        "REQUIRES" => json!({"kind": "complete_requires"}),
        "ASSIGNMENT" => json!({"kind": "complete_assignment", "source": "shop"}),
        "LAYOUT" => json!({"kind": "root_layout", "root": "shop.src", "allowed_children": [
            "shop.src.domain", "shop.src.data", "shop.src.presentation", "shop.src.main_x2e_ts"]}),
        "COMPONENT-CYCLES" => json!({"kind": "no_component_cycles"}),
        "MODULE-CYCLES" => json!({"kind": "no_component_cycles", "level": "module"}),
        "DOMAIN-NO-DATA" => json!({"kind": "forbidden_dependency", "source": "shop.src.domain",
            "target": "shop.src.data", "include_type_checking": true}),
        "DATA-PEERS" => json!({"kind": "sibling_isolation", "members": [
            "shop.src.data.local_x2e_ts", "shop.src.data.remote_x2e_ts"]}),
        "EXTERNAL-COMPLETE" => json!({"kind": "complete_external_scope", "source": "shop"}),
        "EXTERNAL-SHOP" => {
            json!({"kind": "external_dependency_scope", "dependency": "@shop/transport",
            "allowed_sources": ["shop.src.data"]})
        }
        _ => return None,
    };
    Some(common(rule))
}

/// A module of `domain` that no grant names.
pub const ORDER: &str = "shop.src.domain.order_x2e_ts";
/// A module of `data` that no grant names.
pub const REMOTE: &str = "shop.src.data.remote_x2e_ts";

/// The authorized shop tree, with every module of a directory claimed by its component (so the rule
/// `complete_assignment` passes), and `rules` at the root.
pub fn shop_with(rules: Vec<Value>) -> Vec<(&'static str, Value)> {
    let mut nodes = authorized();
    nodes[0].1["rules"] = Value::Array(rules);
    nodes[1].1["modules"] = json!([REPO, INDEX, ORDER]);
    nodes[2].1["modules"] = json!([LOCAL, REMOTE]);
    nodes
}

/// The root node of a test document: the `rules` and the `declarations` of the document are copied as they are, and
/// nothing else of the document is read. A grammar test of a rule or a declaration goes through the node reader.
pub fn root_node_of_rules_and_declarations(document: &Value) -> Value {
    let mut root = node("shop");
    for key in ["rules", "declarations"] {
        if let Some(value) = document.get(key) {
            root[key] = value.clone();
        }
    }
    root
}

/// The node files below `directory` (every `.archkeel.json`), as a repository held in memory.
///
/// # Errors
/// A directory or a file cannot be read.
pub fn repo_of_directory(directory: &std::path::Path) -> std::io::Result<Repo> {
    let mut repo = Repo::default();
    let mut pending = vec![directory.to_path_buf()];
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(&folder)? {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path);
            } else if path
                .file_name()
                .is_some_and(|name| name == ".archkeel.json")
            {
                let relative = path.strip_prefix(directory).unwrap_or(&path);
                repo.0.insert(
                    relative.to_string_lossy().into_owned(),
                    std::fs::read(&path)?,
                );
            }
        }
    }
    Ok(repo)
}

/// The contract of the `F-architecture` fixture tree with `rules` added to its root node.
///
/// # Errors
/// The fixture cannot be read or does not assemble.
pub fn architecture_fixture_contract(
    rules: &[Value],
) -> Result<crate::Contract, Box<dyn std::error::Error>> {
    fixture_contract(rules, false)
}

/// The contract of the shop part of the `F-architecture` fixture: the nodes below `tests` and the rules that
/// name `tests` are left out, so the contract names no module outside the namespace `shop`.
///
/// # Errors
/// The fixture cannot be read or does not assemble.
pub fn architecture_shop_contract(
    rules: &[Value],
) -> Result<crate::Contract, Box<dyn std::error::Error>> {
    fixture_contract(rules, true)
}

fn fixture_contract(
    rules: &[Value],
    shop_only: bool,
) -> Result<crate::Contract, Box<dyn std::error::Error>> {
    let mut repo = repo_of_directory(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/F-architecture"),
    )?;
    if shop_only {
        repo.0.retain(|path, _| !path.starts_with("tests/"));
    }
    let mut root: Value = serde_json::from_slice(repo.0.get(".archkeel.json").ok_or("root node")?)?;
    let head =
        serde_json::json!({"rationale": "r", "provenance": ["p"], "decided_by": "architect"});
    let list = root["rules"].as_array_mut().ok_or("rules")?;
    if shop_only {
        list.retain(|rule| {
            !rule["id"]
                .as_str()
                .is_some_and(|id| id.starts_with("TESTS-"))
        });
    }
    for rule in rules {
        let mut rule = rule.clone();
        for (key, field) in head.as_object().into_iter().flatten() {
            rule[key] = field.clone();
        }
        list.push(rule);
    }
    repo.0
        .insert(".archkeel.json".to_owned(), root.to_string().into_bytes());
    Ok(assemble_directory_tree(&repo)?.comparison().clone())
}
