// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The source receipts of compiled Rust artifacts in one configuration (AD-2040).

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The read receipts of production units, indexed by the Cargo target root.
pub(crate) struct ArtifactSources {
    roots: BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    read: BTreeSet<String>,
    unread: bool,
}

impl ArtifactSources {
    pub(crate) fn new() -> Self {
        Self {
            roots: BTreeMap::new(),
            read: BTreeSet::new(),
            unread: false,
        }
    }

    pub(crate) fn absorb(&mut self, build: &Value, test_unit: bool) {
        if test_unit {
            return;
        }
        let Some((root, children)) = build.get("artifact_sources").and_then(artifact_receipt)
        else {
            self.unread = true;
            return;
        };
        let files = build.get("files").and_then(Value::as_array);
        let paths = files
            .into_iter()
            .flatten()
            .filter_map(|row| row.get(0)?.as_str());
        if !paths.clone().any(|path| path == root) {
            self.unread = true;
            return;
        }
        self.read.extend(paths.map(str::to_owned));
        let modules = self.roots.entry(root.to_owned()).or_default();
        for (name, path) in children {
            modules
                .entry(name.to_owned())
                .or_default()
                .insert(path.to_owned());
        }
    }

    pub(crate) fn includes(&self, root: &str, name: &str, file: &str) -> bool {
        self.read.contains(file)
            && self
                .roots
                .get(root)
                .and_then(|modules| modules.get(name))
                .is_some_and(|paths| paths.contains(file))
    }

    pub(crate) fn excludes(&self, root: &str, name: &str, file: &str) -> bool {
        !self.unread
            && !self.read.contains(file)
            && self
                .roots
                .get(root)
                .is_some_and(|modules| !modules.contains_key(name))
    }
}

type ArtifactReceipt<'a> = (&'a str, Vec<(&'a str, &'a str)>);

fn artifact_receipt(value: &Value) -> Option<ArtifactReceipt<'_>> {
    let [root, modules] = value.as_array()?.as_slice() else {
        return None;
    };
    let children = modules
        .as_array()?
        .iter()
        .map(|module| {
            let [name, file] = module.as_array()?.as_slice() else {
                return None;
            };
            Some((name.as_str()?, file.as_str()?))
        })
        .collect::<Option<_>>()?;
    Some((root.as_str()?, children))
}
