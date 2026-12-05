// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use crate::{ErrorKind, NODE_SCHEMA};
use serde_json::{json, Value};

#[derive(Default)]
struct MemoryTree {
    files: BTreeMap<String, Vec<u8>>,
    directories: BTreeMap<String, Vec<String>>,
    unreadable: Option<String>,
}

impl TreeReader for MemoryTree {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
        Ok(self.files.get(path).cloned())
    }

    fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
        if self.unreadable.as_deref() == Some(dir) {
            return Err(ReadFailure::Unreadable);
        }
        Ok(self.directories.get(dir).cloned().unwrap_or_default())
    }
}

fn node(id: &str) -> Value {
    json!({
        "schema": NODE_SCHEMA,
        "id": id,
        "responsibilities": ["Own its directory."],
        "forbidden_responsibilities": []
    })
}

impl MemoryTree {
    fn add(&mut self, dir: &str, value: Value) {
        let file = if dir.is_empty() {
            NODE_FILE.to_owned()
        } else {
            format!("{dir}/{NODE_FILE}")
        };
        self.files.insert(file, value.to_string().into_bytes());
        let mut path = dir;
        while !path.is_empty() {
            let parent = path.rsplit_once('/').map_or("", |(parent, _)| parent);
            let children = self.directories.entry(parent.to_owned()).or_default();
            if !children.iter().any(|child| child == path) {
                children.push(path.to_owned());
            }
            path = parent;
        }
    }
}

fn shop() -> MemoryTree {
    let mut repo = MemoryTree::default();
    let mut root = node("shop");
    root["requires"] = json!([{"component": "billing", "rationale": "Charge the order."}]);
    root["rules"] = json!([{"kind": "no_component_cycles", "id": "cycles",
        "rationale": "Keep the dependency direction.", "provenance": ["policy.md"],
        "decided_by": "architect", "components": ["billing"]}]);
    root["declarations"] = json!({"facade_budgets": [
        {"component": "billing", "max_names": 2, "provenance": ["policy.md"]}
    ]});
    repo.add("", root);
    repo.add("z-orders", node("orders"));
    let mut billing = node("billing");
    billing["public"] = json!(["shop.billing:charge"]);
    billing["scan"] = json!({"language": "python", "roots": ["."], "namespace": "shop"});
    repo.add("z-orders/subfolder/billing-ui", billing);
    repo.add("a-catalog", node("catalog"));
    repo
}

#[test]
fn assembled_tree_retains_original_nodes_and_presence() {
    let mut repo = shop();
    let mut root = node("shop");
    root["rules"] = json!([]);
    root["public"] = json!(null);
    root["requires"] = json!([
        {"component": "billing", "rationale": "Charge the order."},
        {"component": "orders", "rationale": "Read orders.", "through": []}
    ]);
    repo.add("", root);
    let tree = assemble_directory_tree(&repo).unwrap();
    let documents = tree.directory_nodes().as_ref().unwrap();
    assert_eq!(
        documents.len(),
        tree.revision().as_ref().unwrap().files().len()
    );
    let root = &documents[NODE_FILE];
    assert_eq!(*root.presence().rules(), crate::FieldPresence::Value);
    assert_eq!(*root.presence().public(), crate::FieldPresence::Null);
    assert_eq!(
        *root.presence().requirements()[0].through(),
        crate::FieldPresence::Missing
    );
    assert_eq!(
        *root.presence().requirements()[1].through(),
        crate::FieldPresence::Value
    );
    assert_eq!(root.component().path(), &None);
    assert_eq!(
        documents["z-orders/subfolder/billing-ui/.archkeel.json"]
            .component()
            .id()
            .as_text(),
        "billing"
    );
}

#[test]
fn legacy_canonical_bytes_are_not_a_directory_node_serializer() {
    let tree = assemble_directory_tree(&shop()).unwrap();
    let bytes = crate::canonical_bytes(tree.root());
    assert_eq!(
        crate::parse_node(&bytes).unwrap_err().kind,
        ErrorKind::Version
    );
}

#[test]
fn assembles_three_levels_without_a_component_for_the_gap() {
    let repo = shop();
    let tree = assemble_directory_tree(&repo).unwrap();
    assert_eq!(
        tree.root().components()[0]
            .inside()
            .as_ref()
            .unwrap()
            .as_text(),
        ""
    );
    assert_eq!(tree.mounts().len(), 2);
    let root_mount = &tree.mounts()[0];
    assert_eq!(root_mount.parent().id().as_text(), "shop");
    assert_eq!(
        root_mount.contract().components()[0].id().as_text(),
        "catalog"
    );
    let nested = &tree.mounts()[1];
    assert_eq!(nested.owner_id(), root_mount.parent_id());
    assert_eq!(nested.parent().id().as_text(), "orders");
    assert_eq!(
        nested.parent().inside().as_ref().unwrap().as_text(),
        "z-orders"
    );
    let leaf = &nested.contract().components()[0];
    assert_eq!(leaf.id().as_text(), "billing");
    assert_eq!(leaf.display_name(), "billing-ui");
    assert_eq!(
        leaf.path().as_deref(),
        Some("z-orders/subfolder/billing-ui")
    );
    assert!(leaf.inside().is_none());
    assert!(leaf.scan().is_some());
    assert_eq!(tree.comparison().components().len(), 4);
}

#[test]
fn revision_binds_node_files_and_excludes_provenance_files() {
    let repo = shop();
    let tree = assemble_directory_tree(&repo).unwrap();
    assert_eq!(
        tree.revision().as_ref().unwrap(),
        &ContractRevision::from_files(&repo.files)
    );
    assert_eq!(tree.digest(), tree.revision().as_ref().unwrap().digest());
    assert!(tree.paths().contains(&"policy.md".to_owned()));
    assert_eq!(tree.root().components()[0].path().as_deref(), Some(""));
    assert_eq!(tree.root().components()[0].display_name(), "shop");
    assert_eq!(tree.root().rules().len(), 1);
}

#[test]
fn sorts_unsorted_directory_listings() {
    let mut repo = shop();
    let first = assemble_directory_tree(&repo).unwrap();
    for children in repo.directories.values_mut() {
        children.reverse();
    }
    assert_eq!(first, assemble_directory_tree(&repo).unwrap());
}

#[test]
fn duplicate_id_reports_both_file_paths() {
    let mut repo = shop();
    repo.add("a-catalog", node("billing"));
    assert_eq!(
        assemble_directory_tree(&repo),
        Err(TreeError::DuplicateId {
            id: "billing".to_owned(),
            first_path: "a-catalog/.archkeel.json".to_owned(),
            second_path: "z-orders/subfolder/billing-ui/.archkeel.json".to_owned(),
        })
    );
}

#[test]
fn root_policy_cannot_reuse_a_child_id() {
    let mut repo = shop();
    repo.add("a-catalog", node("cycles"));
    assert_eq!(
        assemble_directory_tree(&repo),
        Err(TreeError::DuplicateId {
            id: "cycles".to_owned(),
            first_path: "a-catalog/.archkeel.json".to_owned(),
            second_path: NODE_FILE.to_owned(),
        })
    );
}

#[test]
fn the_root_id_cannot_be_reused_in_another_directory() {
    let mut repo = shop();
    repo.add("a-catalog", node("shop"));
    assert_eq!(
        assemble_directory_tree(&repo),
        Err(TreeError::DuplicateId {
            id: "shop".to_owned(),
            first_path: NODE_FILE.to_owned(),
            second_path: "a-catalog/.archkeel.json".to_owned(),
        })
    );
}

#[test]
fn unknown_reference_and_self_dependency_report_the_source_path() {
    let mut repo = shop();
    for id in ["unknown", "catalog"] {
        let mut catalog = node("catalog");
        catalog["requires"] = json!([{"component": id, "rationale": "Call the target."}]);
        repo.add("a-catalog", catalog);
        let path = "a-catalog/.archkeel.json".to_owned();
        let error = if id == "catalog" {
            TreeError::SelfDependency {
                path,
                id: id.to_owned(),
            }
        } else {
            TreeError::UnknownReference {
                path,
                id: id.to_owned(),
            }
        };
        assert_eq!(assemble_directory_tree(&repo), Err(error));
    }
}

#[test]
fn rule_and_budget_references_are_checked_against_the_whole_tree() {
    let mut repo = shop();
    repo.add("z-orders/subfolder/billing-ui", node("another"));
    let mut root = node("shop");
    root["rules"] = json!([{"kind": "no_component_cycles", "id": "cycles",
        "rationale": "Keep the dependency direction.", "provenance": ["policy.md"],
        "decided_by": "architect", "components": ["billing"]}]);
    repo.add("", root.clone());
    assert!(
        matches!(assemble_directory_tree(&repo), Err(TreeError::Node { error, .. })
        if error.message.contains("rules[0].components"))
    );
    root["rules"] = json!([]);
    root["declarations"] = json!({"facade_budgets": [
        {"component": "billing", "max_names": 2, "provenance": ["policy.md"]}
    ]});
    repo.add("", root);
    assert!(
        matches!(assemble_directory_tree(&repo), Err(TreeError::Node { error, .. })
        if error.message.contains("facade_budgets[0].component"))
    );
}

#[test]
fn child_rejects_root_fields_even_when_empty() {
    let mut repo = shop();
    for (field, value) in [("rules", json!([])), ("declarations", Value::Null)] {
        let mut child = node("catalog");
        child[field] = value;
        repo.add("a-catalog", child);
        assert_node_error(&repo, "a-catalog/.archkeel.json", ErrorKind::Invalid);
    }
}

#[test]
fn parse_errors_name_the_file_and_keep_the_error_kind() {
    let mut repo = shop();
    let path = "a-catalog/.archkeel.json";
    let mut bad = node("catalog");
    bad["unknown"] = json!(true);
    let duplicate = format!(r#"{{"id":"another",{}"#, &node("catalog").to_string()[1..]);
    for (bytes, kind) in [
        ("{".to_owned(), ErrorKind::Invalid),
        (bad.to_string(), ErrorKind::Invalid),
        (duplicate, ErrorKind::DuplicateKey),
        (
            r#"{"schema_version":"3.26.0","components":[],"rules":[]}"#.to_owned(),
            ErrorKind::Version,
        ),
    ] {
        repo.files.insert(path.to_owned(), bytes.into_bytes());
        assert_node_error(&repo, path, kind);
    }
}

fn assert_node_error(repo: &MemoryTree, file: &str, kind: ErrorKind) {
    assert!(
        matches!(assemble_directory_tree(repo), Err(TreeError::Node { path, error })
        if path == file && error.kind == kind)
    );
}

#[test]
fn refuses_missing_root_and_unreadable_directory() {
    assert_eq!(
        assemble_directory_tree(&MemoryTree::default()),
        Err(TreeError::MissingRoot)
    );
    let mut repo = shop();
    let dir = "z-orders/subfolder".to_owned();
    repo.unreadable = Some(dir.clone());
    assert_eq!(
        assemble_directory_tree(&repo),
        Err(TreeError::Read {
            path: dir,
            failure: ReadFailure::Unreadable,
        })
    );
}

#[test]
fn refuses_absolute_parent_and_non_child_paths() {
    for path in ["../escape", "/escape", "a/nested", r"a\b", "C:outside", "."] {
        let mut repo = shop();
        repo.directories
            .insert(String::new(), vec![path.to_owned()]);
        assert_eq!(
            assemble_directory_tree(&repo),
            Err(TreeError::Read {
                path: path.to_owned(),
                failure: ReadFailure::Escape,
            })
        );
    }
}

#[test]
fn refuses_a_directory_beyond_max_depth() {
    let mut repo = MemoryTree::default();
    repo.add("", node("root"));
    let path = format!("{}x", "x/".repeat(MAX_DEPTH));
    repo.add(&path, node("deep"));
    assert_eq!(
        assemble_directory_tree(&repo),
        Err(TreeError::TooDeep { path })
    );
}

#[test]
fn accepts_the_file_limit_and_refuses_one_more_file() {
    let mut repo = MemoryTree::default();
    repo.add("", node("root"));
    for index in 1..MAX_DIRECTORY_FILES {
        let id = format!("leaf-{index:04}");
        repo.add(&id, node(&id));
    }
    assert_eq!(
        assemble_directory_tree(&repo)
            .unwrap()
            .revision()
            .as_ref()
            .unwrap()
            .files()
            .len(),
        MAX_DIRECTORY_FILES
    );
    repo.add("overflow", node("overflow"));
    assert_eq!(
        assemble_directory_tree(&repo),
        Err(TreeError::Read {
            path: "overflow/.archkeel.json".to_owned(),
            failure: ReadFailure::TooMany,
        })
    );
}
