// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Make a usable contract from the bounded scan reader or from the node map of a harness request
//! (AD-366, AD-3405). The contract is one marker-6 directory tree. The scan checks the tree before
//! collection; a request of the `harness` feature (a test build) supplies the node files in a map.

use std::collections::BTreeMap;
#[cfg(any(test, feature = "harness"))]
use std::collections::BTreeSet;

use archkeel_contract::policy::ContractTree;
#[cfg(any(test, feature = "harness"))]
use archkeel_contract::policy::{assemble_directory_tree, ReadFailure, TreeReader};
use archkeel_contract::{
    head_of, kind_of, uml_target_id, Contract, DeclaredTypeKind, Hold, RuleKind,
};
use archkeel_model::{Need, Needs, UmlDeclared, UmlGap, UmlPart, UmlTarget};

/// The most nested files that a contract tree and its provenance documents can name in one scan.
pub(crate) const MAX_NODE_FILES: usize = 1024;

/// The root node file at its repository path and its bytes: the contract source of the frame.
#[derive(Clone, Debug)]
pub(crate) struct ContractInput {
    pub(crate) path: String,
    pub(crate) bytes: Vec<u8>,
}

/// The contract of a linked scan, or the node files of a harness request.
pub(crate) enum RunTree {
    Prepared(Box<Usable>),
    /// The node files of a harness request: repository path to bytes.
    #[cfg(any(test, feature = "harness"))]
    Supplied(BTreeMap<String, Vec<u8>>),
}

/// A tree reader over the node files of a request: no file system is read.
#[cfg(any(test, feature = "harness"))]
pub(crate) struct NodeMap(pub(crate) BTreeMap<String, Vec<u8>>);

#[cfg(any(test, feature = "harness"))]
impl TreeReader for NodeMap {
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

/// What the engine knows of the contract.
#[derive(Debug)]
pub(crate) enum ContractState {
    /// Parsed and assembled: the id and kind of each rule of the tree.
    Parsed(BTreeMap<String, RuleKind>),
    /// The node files are not a valid contract tree, or the tree has a named error.
    #[cfg_attr(not(any(test, feature = "harness")), expect(dead_code))]
    Refused(String),
}

/// A contract that the core can use: the flat projection of the directory tree.
#[derive(Debug)]
pub(crate) struct Usable {
    pub(crate) root: Contract,
    /// The UML target row input when a contract of the tree has `declarations.uml`.
    pub(crate) uml: Option<UmlTarget>,
    /// What a marker-6 contract declares and no check reads yet. Each becomes a named UNKNOWN (S6a).
    pub(crate) holds: Vec<Hold>,
    /// True for a marker-6 directory contract: the model owns modules by directory (S5a).
    pub(crate) directories: bool,
    /// The path and digest of each node file of a marker-6 tree, children included. The frame binds them
    /// independently of how the model reads the tree (Codex #2496).
    pub(crate) node_files: Vec<(String, String)>,
    /// The revision of the whole tree: the digest of every node file path and content (`ContractRevision`). The frame
    /// names the contract by it. Empty when the tree has no revision.
    pub(crate) revision: String,
    /// The directories that `scan.exclude` took out of the node walk, and the node files that this skipped.
    pub(crate) node_walk: NodeWalk,
}

/// What the node walk skipped: shown in the frame, so a reader sees what the tree does not hold.
#[derive(Clone, Debug, Default, ::serde::Serialize, ::schemars::JsonSchema)]
pub(crate) struct NodeWalk {
    pub(crate) excluded: Vec<String>,
    pub(crate) node_files_skipped: usize,
}

impl Usable {
    pub(crate) fn collection_intent(&self) -> Vec<&Contract> {
        vec![&self.root]
    }

    /// The scoped rules of the validated contract tree.
    pub(crate) fn state(&self) -> ContractState {
        let rules = self
            .root
            .rules()
            .iter()
            .filter(|rule| archkeel_contract::is_binding(rule))
            .map(|rule| (head_of(rule).id().as_text().to_owned(), kind_of(rule)))
            .collect();
        ContractState::Parsed(rules)
    }

    /// The rationale of each rule in the validated tree, keyed by its scoped id.
    pub(crate) fn rationales(&self) -> std::collections::BTreeMap<String, String> {
        self.root
            .rules()
            .iter()
            .map(|rule| {
                let head = head_of(rule);
                (head.id().as_text().to_owned(), head.rationale().clone())
            })
            .collect()
    }

    /// Each declaration that restricts a member, or that a member read can fulfil.
    fn reads_members(&self) -> bool {
        let components = self.root.components().iter();
        let mut grants = components.flat_map(|component| component.requires().iter().flatten());
        grants.any(|grant| *grant.required()) || self.restricts_members()
    }

    fn restricts_members(&self) -> bool {
        self.root.components().iter().any(|component| {
            component
                .requires()
                .iter()
                .flatten()
                .any(|req| !req.uses().is_empty() || !req.type_bindings().is_empty())
                || component.planned().iter().flatten().next().is_some()
        }) || self.root.declared_types().iter().any(|spec| {
            spec.lifecycle.is_none()
                && matches!(
                    spec.kind,
                    DeclaredTypeKind::Opaque
                        | DeclaredTypeKind::Projection
                        | DeclaredTypeKind::SelectedRecord
                )
        })
    }

    /// True when a rule of this contract checks who reads a restricted member (AD-4112).
    pub(crate) fn needs_member_types(&self) -> bool {
        let mut rules = self.root.rules().iter();
        rules.any(|rule| matches!(archkeel_contract::kind_of(rule), RuleKind::CompleteRequires))
            && self.restricts_members()
    }

    /// What the run of this contract tree needs beyond the module and import facts (AD-512).
    /// This is the one owner of the needs of a run: a new reason is one more `Need`.
    pub(crate) fn needs(&self) -> Needs {
        let target = matches!(self.uml, Some(UmlTarget::Compare(_)));
        let (mut published, mut interface, mut requires) = (false, false, false);
        for rule in self.root.rules() {
            match archkeel_contract::kind_of(rule) {
                RuleKind::UnusedPublic => published = true,
                RuleKind::InterfaceBoundary => interface = true,
                RuleKind::CompleteRequires => requires = true,
                // `needs_conformity` below also reads the default rule.
                RuleKind::SignatureConformity => {}
                // These kinds add no need.
                RuleKind::Limit
                | RuleKind::ForbiddenDependency
                | RuleKind::ForbiddenConstruct
                | RuleKind::ExternalDependencyScope
                | RuleKind::CompleteAssignment
                | RuleKind::RootLayout
                | RuleKind::CompleteExternalScope
                | RuleKind::LayerOrder
                | RuleKind::NoComponentCycles
                | RuleKind::SiblingIsolation => {}
            }
        }
        let signatures = self.root.needs_conformity();
        let grant_uses = requires && self.reads_members();
        let grant_constants = requires
            && self.root.components().iter().any(|component| {
                component
                    .requires()
                    .iter()
                    .flatten()
                    .any(|grant| !grant.constant_bindings().is_empty())
            });
        Needs::from_reasons(
            target
                .then_some(Need::UmlTarget)
                .into_iter()
                .chain(published.then_some(Need::UnusedPublic))
                .chain(interface.then_some(Need::InterfaceBoundary))
                .chain(signatures.then_some(Need::SignatureConformity))
                .chain(grant_uses.then_some(Need::GrantUses))
                .chain(grant_constants.then_some(Need::GrantConstants)),
        )
    }
}

/// Load the node files of a harness request as the scan loads a directory tree.
#[cfg(any(test, feature = "harness"))]
pub(crate) fn load(nodes: BTreeMap<String, Vec<u8>>) -> Result<Usable, ContractState> {
    directory_tree(&NodeMap(nodes), "").map_err(ContractState::Refused)
}

/// The contract of a marker-6 directory tree, as Eval reads it: one flat contract that holds every
/// component, so no mount and no domain exist. Its holds travel with it. The v6 document stays in the
/// tree; this is the derived projection (AD-3405).
pub(crate) fn usable_of_tree(tree: &ContractTree) -> Usable {
    let root = tree.comparison().clone();
    Usable {
        uml: uml_target(&root),
        root,
        holds: tree.holds().clone(),
        directories: true,
        revision: tree
            .revision()
            .as_ref()
            .map(|revision| revision.digest().as_text().to_owned())
            .unwrap_or_default(),
        node_files: tree
            .revision()
            .iter()
            .flat_map(|revision| revision.files())
            .map(|(path, digest)| (path.clone(), digest.as_text().to_owned()))
            .collect(),
        node_walk: NodeWalk {
            excluded: tree.excluded().clone(),
            node_files_skipped: *tree.skipped_node_files(),
        },
    }
}

/// True when the contract bytes are a flat contract document (the retired format): a JSON object with a
/// `schema_version` and no marker-6 `schema`.
pub(crate) fn is_flat(bytes: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(bytes)
        .ok()
        .is_some_and(|value| value.get("schema_version").is_some() && value.get("schema").is_none())
}

/// Read a marker-6 directory contract through the bounded repository reader, as a scan does.
///
/// A configuration reads the whole tree. One in a directory must belong to a part of the tree (`part`).
#[cfg(any(test, feature = "harness"))]
pub(crate) fn directory_tree(reader: &impl TreeReader, config_dir: &str) -> Result<Usable, String> {
    let tree =
        assemble_directory_tree(reader).map_err(|error| format!("directory contract: {error}"))?;
    let usable = usable_of_tree(&tree);
    if config_dir.is_empty() {
        return Ok(usable);
    }
    // A part scan judges the whole tree on the evidence of its own roots: Eval reads UNKNOWN for each rule whose
    // components lie outside them. The configuration must belong to a part of the tree.
    let parts = crate::part::parts_of(&tree, reader, None).map_err(|refusal| refusal.reason)?;
    crate::part::part_at(&parts, config_dir)?;
    Ok(usable)
}

/// The input of the one UML target row of a tree: the reference engine names one target for the declared intent
/// of the contract (AD-470). `None` when the contract has no `declarations.uml`.
fn uml_target(root: &Contract) -> Option<UmlTarget> {
    let parts: Vec<UmlPart> = root
        .declarations()
        .as_ref()
        .and_then(|declarations| declarations.uml().as_ref())
        .map(|found| UmlPart {
            target: found.clone(),
        })
        .into_iter()
        .collect();
    if parts.is_empty() {
        return None;
    }
    let declared = UmlDeclared { parts };
    let (entities, relationships, scopes) = declared.counts();
    Some(if entities + relationships + scopes == 0 {
        UmlTarget::Gap(UmlGap::Empty)
    } else {
        UmlTarget::Compare(Box::new(declared))
    })
}

/// The UML target row of a tree with `declarations.uml` in any of its contracts, at `path`: its
/// id and its input (AD-470, AD-494).
pub(crate) fn uml_row(contract: Option<&Usable>, path: &str) -> Option<(String, UmlTarget)> {
    let target = contract?.uml.clone()?;
    Some((uml_target_id(path).as_text().to_owned(), target))
}

#[cfg(test)]
#[path = "../tests/unit/contract_tests.rs"]
mod tests;
