// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Test support (feature `test-support`, never a default feature, enabled only by the dev-dependencies of the test
//! crates): a marker-6 directory tree built in memory from node values. One builder for every Rust test crate.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};

use crate::policy::{assemble_directory_tree, ContractTree, ReadFailure, TreeError, TreeReader};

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
