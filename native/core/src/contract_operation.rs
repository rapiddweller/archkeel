// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read declared architecture through the repository boundary without starting a collector.

use archkeel_collect::{ContractDirectories, ContractFiles, DirectoryReadError, Identity};
use archkeel_contract::policy::{
    assemble_directory_tree, ContractTree, ReadFailure, TreeError, TreeReader, NODE_FILE,
};
use archkeel_contract::{head_of, Lifecycle, Rule, Selector};

use crate::contract_result::{
    Component, ContractResult, Issue, IssueKind, LayerOrder, Outcome, Require, Revision,
    ScanSummary,
};

struct RepositoryReader(ContractDirectories);

impl TreeReader for RepositoryReader {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
        self.0.read(path).map_err(read_failure)
    }

    fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
        self.0.child_dirs(dir).map_err(read_failure)
    }
}

fn read_failure(error: DirectoryReadError) -> ReadFailure {
    match error {
        DirectoryReadError::Unreadable => ReadFailure::Unreadable,
        DirectoryReadError::Escape => ReadFailure::Escape,
        DirectoryReadError::TooMany => ReadFailure::TooMany,
    }
}

pub(crate) fn read(identity: &Identity<'_>, budget: u64) -> ContractResult {
    let reader = match ContractFiles::directory(identity, budget) {
        Ok(directories) => RepositoryReader(directories),
        Err(error) => {
            return refused(Issue {
                kind: IssueKind::Unreadable,
                path: String::new(),
                component_id: None,
                message: error.to_string(),
            })
        }
    };
    match assemble_directory_tree(&reader) {
        Ok(tree) => completed(&tree, &reader.0),
        Err(error) => refused(issue(error)),
    }
}

fn completed(tree: &ContractTree, reader: &ContractDirectories) -> ContractResult {
    let with_parent = tree.mounts().iter().flat_map(|mount| {
        let parent = mount.parent().id().as_text();
        mount
            .contract()
            .components()
            .iter()
            .map(move |item| (item, Some(parent)))
    });
    let root = tree.root().components().iter().map(|item| (item, None));
    let mut components = Vec::new();
    let mut requires = Vec::new();
    for (item, parent) in root.chain(with_parent) {
        components.push(component(item, parent, reader.root_name()));
        requires.extend(item.requires().iter().flatten().map(|require| Require {
            source: item.id().as_text().to_owned(),
            target: require.component().as_text().to_owned(),
            rationale: require.rationale().clone(),
            through: selectors(require.through()),
        }));
    }
    let layers = tree
        .root()
        .rules()
        .iter()
        .filter_map(|rule| match rule {
            Rule::LayerOrder(order) => Some(LayerOrder {
                rule: head_of(rule).id().as_text().to_owned(),
                layers: order.layers().clone(),
            }),
            _ => None,
        })
        .collect();
    let (git_head, dirty) = reader.git_state();
    ContractResult {
        outcome: Outcome::Completed,
        revision: tree.revision().as_ref().map(|revision| Revision {
            digest: revision.digest().as_text().to_owned(),
            files: revision
                .files()
                .iter()
                .map(|(path, digest)| (path.clone(), digest.as_text().to_owned()))
                .collect(),
        }),
        git_head,
        dirty,
        issues: Vec::new(),
        components,
        requires,
        layers,
    }
}

fn component(
    item: &archkeel_contract::Component,
    parent: Option<&str>,
    root_name: Option<&str>,
) -> Component {
    let path = item.path().as_deref().unwrap_or_default();
    let name = if path.is_empty() {
        root_name.unwrap_or(item.display_name())
    } else {
        item.display_name()
    };
    Component {
        id: item.id().as_text().to_owned(),
        path: path.to_owned(),
        parent: parent.map(str::to_owned),
        name: name.to_owned(),
        responsibilities: item.responsibilities().clone(),
        forbidden_responsibilities: item.forbidden_responsibilities().clone(),
        layer: item.layer().clone(),
        planned: *item.lifecycle() == Some(Lifecycle::Planned),
        public: selectors(item.public().as_deref().unwrap_or_default()),
        scan: item.scan().as_ref().map(|scan| ScanSummary {
            language: scan.language().clone(),
            roots: scan.roots().clone(),
            namespace: scan.namespace().clone(),
        }),
    }
}

fn selectors(items: &[Selector]) -> Vec<String> {
    items.iter().map(|item| item.as_text().to_owned()).collect()
}

fn refused(issue: Issue) -> ContractResult {
    ContractResult {
        outcome: Outcome::Refused,
        revision: None,
        git_head: None,
        dirty: None,
        issues: vec![issue],
        components: Vec::new(),
        requires: Vec::new(),
        layers: Vec::new(),
    }
}

fn issue(error: TreeError) -> Issue {
    let message = error.to_string();
    let (kind, path, component_id) = match error {
        TreeError::MissingRoot => (IssueKind::MissingRoot, NODE_FILE.to_owned(), None),
        TreeError::Read { path, failure } => {
            let kind = match failure {
                ReadFailure::Escape => IssueKind::UnsafePath,
                ReadFailure::TooMany => IssueKind::TooManyFiles,
                ReadFailure::Unreadable => IssueKind::Unreadable,
            };
            (kind, path, None)
        }
        TreeError::TooDeep { path } => (IssueKind::TooDeep, path, None),
        TreeError::Node { path, .. } => (IssueKind::InvalidNode, path, None),
        TreeError::DuplicateId {
            id, second_path, ..
        } => (IssueKind::DuplicateId, second_path, Some(id)),
        TreeError::UnknownReference { id, path } => (IssueKind::UnknownReference, path, Some(id)),
        TreeError::SelfDependency { id, path } => (IssueKind::InvalidNode, path, Some(id)),
        TreeError::UnsafeRootPath | TreeError::Source(..) | TreeError::Issues(_) => {
            (IssueKind::InvalidNode, NODE_FILE.to_owned(), None)
        }
    };
    Issue {
        kind,
        path,
        component_id,
        message,
    }
}
