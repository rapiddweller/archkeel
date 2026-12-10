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
use crate::rule::Rule;

record!(
    pub(crate),
    /// One mounted inside contract. Its IDs are in the scope of the component that names it.
    InsideMount {
        /// The component that names the inside contract.
        parent: Component,
        /// The id of the component that owns the mount.
        owner_id: String,
        /// The id of the parent contract.
        parent_id: String,
        /// The JSON pointer to the mount in the parent contract.
        pointer: String,
        /// The repository path of the inside contract.
        path: String,
        /// The identity of the inside contract in the tree.
        identity: String,
        /// The inside contract.
        contract: Contract,
        /// The digest of the contract file.
        digest: ContractDigest,
        /// The digest of the canonical bytes.
        canonical_digest: ContractDigest,
    }
);

record!(
    pub(crate),
    /// A root contract and every inside contract that it mounts, checked as one value.
    ContractTree {
        /// The root contract.
        root: Contract,
        /// The inside contracts that the root mounts.
        mounts: Vec<InsideMount>,
        /// The read and write paths.
        paths: Vec<String>,
        /// The digest of the contract file.
        digest: ContractDigest,
        /// The digest that the comparison uses.
        comparison_digest: ContractDigest,
        /// The comparison of the old and the new contract.
        comparison: Contract,
        /// The revision of the files read for a directory contract tree.
        #[serde(skip_serializing_if = "Option::is_none")]
        revision: Option<ContractRevision>,
        /// The validated marker-6 documents, as read, keyed by file. This is the one export of a marker-6 contract (AD-3405).
        #[serde(skip)]
        documents: BTreeMap<String, serde_json::Value>,
        /// What a marker-6 contract declares and this build cannot check, so a verdict must not rest on it.
        #[serde(skip)]
        holds: Vec<crate::node6_semantic::Hold>,
        /// The signatures that the marker-6 nodes declare (the interface to the conformity of Eval).
        #[serde(skip)]
        signatures: Vec<crate::node6_signatures::DeclaredSignature>,
        /// The data types that the marker-6 nodes declare, projected for Eval.
        #[serde(skip)]
        declared_types: Vec<crate::node6_declarations::DeclaredTypeSpec>,
        /// The constants that the marker-6 nodes declare, projected for Eval.
        #[serde(skip)]
        declared_constants: Vec<crate::node6_declarations::DeclaredConstant>,
        /// The directories that the root `scan.exclude` takes out of the node walk, sorted.
        #[serde(skip)]
        excluded: Vec<String>,
        /// The node files of the excluded directories that the walk did not read (a foreign root contract each).
        #[serde(skip)]
        skipped_node_files: usize,
    }
);

impl ContractTree {
    /// The contract of one part of a system: the components that `keep_component` accepts and the rules that
    /// `keep_rule` accepts. The caller decides which part owns which component and rule; this only cuts.
    #[must_use]
    pub fn for_part(
        &self,
        keep_component: impl Fn(&Component) -> bool,
        keep_rule: impl Fn(&Rule) -> bool,
    ) -> Contract {
        let mut part = self.comparison.clone();
        part.components.retain(keep_component);
        part.rules.retain(keep_rule);
        part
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
