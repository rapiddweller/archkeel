// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read declared architecture through the repository boundary without starting a collector.

use archkeel_contract::policy::{
    assemble_directory_tree, ContractTree, ReadFailure, TreeError, TreeReader, NODE_FILE,
};
use archkeel_contract::{head_of, kind_of, rule_components, Lifecycle, Rule, Selector};
use archkeel_runner::migration::MIGRATION_HINT;
use archkeel_runner::{ContractDirectories, ContractFiles, DirectoryReadError, Identity};

use crate::contract_result::{
    Component, ContractResult, DeclarationSummary, HoldRow, Issue, IssueKind, LayerOrder, Outcome,
    PremiseSummary, Require, Revision, RuleSummary, ScanSummary,
};

pub(crate) struct RepositoryReader(pub(crate) ContractDirectories);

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
        DirectoryReadError::Unreadable
        | DirectoryReadError::Changed
        | DirectoryReadError::Residue
        | DirectoryReadError::Misplaced
        | DirectoryReadError::Leftover => ReadFailure::Unreadable,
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
    // One lock, one assembly: the documents and the revision of the answer describe the same snapshot.
    let snapshot = reader.0.guarded(|| {
        assemble_directory_tree(&reader).map(|tree| {
            let revision = archkeel_contract::tree_revision(&tree, &reader);
            (tree, revision)
        })
    });
    match snapshot {
        Ok(Ok((tree, revision))) => {
            let mut result = completed(&tree, &reader.0);
            match revision {
                Ok(revision) => result.document_revision = Some(revision),
                Err(error) => result.document_revision_error = Some(format!("{error:?}")),
            }
            result
        }
        Ok(Err(error)) => refused(issue(error)),
        Err(_) => refused(Issue {
            kind: IssueKind::Unreadable,
            path: String::new(),
            component_id: None,
            message: "the contract store cannot take its read guard".to_owned(),
        }),
    }
}

pub(crate) fn components(
    tree: &ContractTree,
) -> impl Iterator<Item = (&archkeel_contract::Component, Option<&str>)> {
    let with_parent = tree.mounts().iter().flat_map(|mount| {
        let parent = mount.parent().id().as_text();
        mount
            .contract()
            .components()
            .iter()
            .map(move |item| (item, Some(parent)))
    });
    let root = tree.root().components().iter().map(|item| (item, None));
    root.chain(with_parent)
}

fn completed(tree: &ContractTree, reader: &ContractDirectories) -> ContractResult {
    let mut components = Vec::new();
    let mut requires = Vec::new();
    for (item, parent) in self::components(tree) {
        components.push(component(item, parent, reader.root_name()));
        requires.extend(item.requires().iter().flatten().map(|require| Require {
            source: item.id().as_text().to_owned(),
            target: require.component().as_text().to_owned(),
            rationale: require.rationale().clone(),
            through: selectors(require.through()),
            granted_operations: require.granted_operations().clone(),
            type_bindings: require.type_bindings().clone(),
            effective_uses: require.uses().clone(),
            decided_by: *require.decided_by(),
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
        schema_version: "archkeel-core-contract-2",
        outcome: Outcome::Completed,
        contract_schema: Some(archkeel_contract::NODE_SCHEMA),
        contract: Some(tree.comparison().clone()),
        documents: Some(tree.documents().clone()),
        holds: tree
            .holds()
            .iter()
            .map(|hold| HoldRow {
                capability: hold.capability,
                field: hold.field,
                component: hold.component.clone(),
                item: hold.item.clone(),
            })
            .collect(),
        document_revision: None,
        document_revision_error: None,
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
        rules: tree.root().rules().iter().map(rule_summary).collect(),
        declarations: tree
            .root()
            .declarations()
            .as_ref()
            .map(|declared| DeclarationSummary {
                premises: declared
                    .premises()
                    .iter()
                    .map(|item| PremiseSummary {
                        id: item.id().as_text().to_owned(),
                        name: *item.name(),
                    })
                    .collect(),
                window_patterns: declared.window_patterns().len(),
            }),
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
        is_planned: *item.lifecycle() == Some(Lifecycle::Planned),
        planned: item.planned().as_deref().map(selectors),
        decided_by: *item.decided_by(),
        public: selectors(item.public().as_deref().unwrap_or_default()),
        scan: item.scan().as_ref().map(|scan| ScanSummary {
            language: scan.language().clone(),
            roots: scan.roots().clone(),
            namespace: scan.namespace().clone(),
            tsconfig: scan.tsconfig().clone(),
        }),
    }
}

fn rule_summary(rule: &Rule) -> RuleSummary {
    let head = head_of(rule);
    RuleSummary {
        id: head.id().as_text().to_owned(),
        kind: kind_of(rule),
        effect: *head.effect(),
        rationale: head.rationale().clone(),
        decided_by: *head.decided_by(),
        components: rule_components(rule)
            .map(|items| items.iter().map(|item| item.as_text().to_owned()).collect()),
    }
}

fn selectors(items: &[Selector]) -> Vec<String> {
    items.iter().map(|item| item.as_text().to_owned()).collect()
}

fn refused(issue: Issue) -> ContractResult {
    ContractResult {
        schema_version: "archkeel-core-contract-2",
        outcome: Outcome::Refused,
        contract_schema: None,
        contract: None,
        documents: None,
        holds: Vec::new(),
        revision: None,
        document_revision: None,
        document_revision_error: None,
        git_head: None,
        dirty: None,
        issues: vec![issue],
        components: Vec::new(),
        requires: Vec::new(),
        layers: Vec::new(),
        rules: Vec::new(),
        declarations: None,
    }
}

/// The refusal text of a tree error. A retired contract generation also names the 4.x guide.
pub(crate) fn tree_error_text(error: &TreeError) -> String {
    if error.is_retired_generation() {
        format!("{error}. {MIGRATION_HINT}")
    } else {
        error.to_string()
    }
}

fn issue(error: TreeError) -> Issue {
    let message = tree_error_text(&error);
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
        TreeError::SelfDependency { id, path } | TreeError::ExcludeHidesComponent { id, path } => {
            (IssueKind::InvalidNode, path, Some(id))
        }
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
