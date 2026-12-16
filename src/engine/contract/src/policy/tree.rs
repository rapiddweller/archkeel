// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The checked value of a marker-6 contract tree: the root node, one record for each nested node, the paths read
//! and the digests (AD-3405).

use std::collections::{BTreeMap, BTreeSet};

use crate::canonical::canonical_digest;
use crate::document::Contract;
use crate::model::{Component, ContractDigest};
use crate::policy::revision::ContractRevision;

/// One mounted inside contract. Its IDs are in the scope of the component that names it.
#[derive(Clone, Debug, PartialEq, Eq, ::serde::Serialize, ::schemars::JsonSchema)]
pub struct InsideMount {
    /// The component that names the inside contract.
    pub(crate) parent: Component,
    /// The id of the component that owns the mount.
    pub(crate) owner_id: String,
    /// The id of the parent contract.
    pub(crate) parent_id: String,
    /// The JSON pointer to the mount in the parent contract.
    pub(crate) pointer: String,
    /// The repository path of the inside contract.
    pub(crate) path: String,
    /// The identity of the inside contract in the tree.
    pub(crate) identity: String,
    /// The inside contract.
    pub(crate) contract: Contract,
    /// The digest of the contract file.
    pub(crate) digest: ContractDigest,
    /// The digest of the canonical bytes.
    pub(crate) canonical_digest: ContractDigest,
}

impl InsideMount {
    /// The component that names the inside contract.
    pub fn parent(&self) -> &Component {
        &self.parent
    }
    /// The id of the component that owns the mount.
    pub fn owner_id(&self) -> &String {
        &self.owner_id
    }
    /// The id of the parent contract.
    pub fn parent_id(&self) -> &String {
        &self.parent_id
    }
    /// The JSON pointer to the mount in the parent contract.
    pub fn pointer(&self) -> &String {
        &self.pointer
    }
    /// The repository path of the inside contract.
    pub fn path(&self) -> &String {
        &self.path
    }
    /// The identity of the inside contract in the tree.
    pub fn identity(&self) -> &String {
        &self.identity
    }
    /// The inside contract.
    pub fn contract(&self) -> &Contract {
        &self.contract
    }
    /// The digest of the contract file.
    pub fn digest(&self) -> &ContractDigest {
        &self.digest
    }
    /// The digest of the canonical bytes.
    pub fn canonical_digest(&self) -> &ContractDigest {
        &self.canonical_digest
    }
}

/// A root contract and every inside contract that it mounts, checked as one value.
// Written as a plain struct rather than `record!` so the scan reads `serde_json::Value` and
// grammar paths directly without a macro-body gap.
#[derive(Clone, Debug, PartialEq, Eq, ::serde::Serialize, ::schemars::JsonSchema)]
pub struct ContractTree {
    /// The root contract.
    pub(crate) root: Contract,
    /// The inside contracts that the root mounts.
    pub(crate) mounts: Vec<InsideMount>,
    /// The read and write paths.
    pub(crate) paths: Vec<String>,
    /// The digest of the contract file.
    pub(crate) digest: ContractDigest,
    /// The digest that the comparison uses.
    pub(crate) comparison_digest: ContractDigest,
    /// The comparison of the old and the new contract.
    pub(crate) comparison: Contract,
    /// The revision of the files read for a directory contract tree.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) revision: Option<ContractRevision>,
    /// The validated marker-6 documents, as read, keyed by file. This is the one export of a marker-6 contract (AD-3405).
    #[serde(skip)]
    pub(crate) documents: BTreeMap<String, serde_json::Value>,
    /// What a marker-6 contract declares and this build cannot check, so a verdict must not rest on it.
    #[serde(skip)]
    pub(crate) holds: Vec<crate::grammar::semantic::Hold>,
    /// The signatures that the marker-6 nodes declare (the interface to the conformity of Eval).
    #[serde(skip)]
    pub(crate) signatures: Vec<crate::grammar::signatures::DeclaredSignature>,
    /// The data types that the marker-6 nodes declare, projected for Eval.
    #[serde(skip)]
    pub(crate) declared_types: Vec<crate::grammar::declarations::DeclaredTypeSpec>,
    /// The constants that the marker-6 nodes declare, projected for Eval.
    #[serde(skip)]
    pub(crate) declared_constants: Vec<crate::grammar::declarations::DeclaredConstant>,
    /// The directories that the root `scan.exclude` takes out of the node walk, sorted.
    #[serde(skip)]
    pub(crate) excluded: Vec<String>,
    /// The node files of the excluded directories that the walk did not read (a foreign root contract each).
    #[serde(skip)]
    pub(crate) skipped_node_files: usize,
}

impl ContractTree {
    /// The root contract.
    pub fn root(&self) -> &Contract {
        &self.root
    }
    /// The inside contracts that the root mounts.
    pub fn mounts(&self) -> &Vec<InsideMount> {
        &self.mounts
    }
    /// The read and write paths.
    pub fn paths(&self) -> &Vec<String> {
        &self.paths
    }
    /// The digest of the contract file.
    pub fn digest(&self) -> &ContractDigest {
        &self.digest
    }
    /// The digest that the comparison uses.
    pub fn comparison_digest(&self) -> &ContractDigest {
        &self.comparison_digest
    }
    /// The comparison of the old and the new contract.
    pub fn comparison(&self) -> &Contract {
        &self.comparison
    }
    /// The revision of the files read for a directory contract tree.
    pub fn revision(&self) -> &Option<ContractRevision> {
        &self.revision
    }
    /// The validated marker-6 documents, as read, keyed by file. This is the one export of a marker-6 contract (AD-3405).
    pub fn documents(&self) -> &BTreeMap<String, serde_json::Value> {
        &self.documents
    }
    /// What a marker-6 contract declares and this build cannot check, so a verdict must not rest on it.
    pub fn holds(&self) -> &Vec<crate::grammar::semantic::Hold> {
        &self.holds
    }
    /// The signatures that the marker-6 nodes declare (the interface to the conformity of Eval).
    pub fn signatures(&self) -> &Vec<crate::grammar::signatures::DeclaredSignature> {
        &self.signatures
    }
    /// The data types that the marker-6 nodes declare, projected for Eval.
    pub fn declared_types(&self) -> &Vec<crate::grammar::declarations::DeclaredTypeSpec> {
        &self.declared_types
    }
    /// The constants that the marker-6 nodes declare, projected for Eval.
    pub fn declared_constants(&self) -> &Vec<crate::grammar::declarations::DeclaredConstant> {
        &self.declared_constants
    }
    /// The directories that the root `scan.exclude` takes out of the node walk, sorted.
    pub fn excluded(&self) -> &Vec<String> {
        &self.excluded
    }
    /// The node files of the excluded directories that the walk did not read (a foreign root contract each).
    pub fn skipped_node_files(&self) -> &usize {
        &self.skipped_node_files
    }
}

/// The deepest directory of a tree: the bound of the Dart collector (lead decision L-24).
pub(crate) const MAX_DEPTH: usize = 900;

/// The most node files of one tree: 1,024 nested files plus the root.
pub(crate) const MAX_DIRECTORY_FILES: usize = 1025;

/// The SHA-256 of the joined hex digests, or the one digest of a tree without mounts.
fn joined(first: ContractDigest, rest: impl Iterator<Item = ContractDigest>) -> ContractDigest {
    let mut text = first.0.clone();
    let mut any = false;
    for digest in rest {
        text.push_str(&digest.0);
        any = true;
    }
    if any {
        ContractDigest::of_bytes(text.as_bytes())
    } else {
        first
    }
}

pub(crate) fn finish(
    root: Contract,
    mounts: Vec<InsideMount>,
    paths: BTreeSet<String>,
    revision: Option<ContractRevision>,
) -> ContractTree {
    let digest = revision.as_ref().map_or_else(
        || joined(root.digest.clone(), mounts.iter().map(|m| m.digest.clone())),
        |revision| revision.digest().clone(),
    );
    let canonical = mounts.iter().map(|m| m.canonical_digest.clone());
    let comparison_digest = joined(canonical_digest(&root), canonical);
    let mut comparison = root.clone();
    for mount in &mounts {
        comparison
            .components
            .extend(mount.contract.components.iter().cloned());
        comparison
            .rules
            .extend(mount.contract.rules.iter().cloned());
    }
    ContractTree {
        root,
        mounts,
        paths: paths.into_iter().collect(),
        digest,
        comparison_digest,
        comparison,
        revision,
        documents: BTreeMap::new(),
        holds: Vec::new(),
        signatures: Vec::new(),
        declared_types: Vec::new(),
        declared_constants: Vec::new(),
        excluded: Vec::new(),
        skipped_node_files: 0,
    }
}
