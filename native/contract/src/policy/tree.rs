// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Assemble the tree of a root contract and its inside contracts: the identity
//! of a mount is its normalized reference. The walk is depth first in the order of the components.

use std::collections::{BTreeMap, BTreeSet};

use crate::canonical::canonical_digest;
use crate::contract::parse_file;
use crate::document::{Contract, ParsedContract};
use crate::model::{Component, ContractDigest};
use crate::policy::issue::{IssueKind, Place, SourceProblem, TreeError, TreeIssue};
use crate::policy::reference::{identity, safe};
use crate::policy::revision::ContractRevision;
use crate::policy::scope::{
    provenance_paths, record_ids, scope_key, scoped_contract, unsupported_fields,
};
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
        documents: Option<BTreeMap<String, serde_json::Value>>,
        /// What a marker-6 contract declares and this build cannot check, so a verdict must not rest on it.
        #[serde(skip)]
        holds: Vec<crate::node6_semantic::Hold>,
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
        let mut part = self.flat_contract();
        part.components.retain(keep_component);
        part.rules.retain(keep_rule);
        part
    }

    /// The contract of a marker-6 directory tree as Eval reads it: every component in one flat contract,
    /// with no mount (AD-3405). The v6 documents stay in the tree; this is the derived projection.
    #[must_use]
    pub fn flat_contract(&self) -> Contract {
        let mut flat = self.comparison.clone();
        for component in &mut flat.components {
            component.inside = None;
        }
        flat
    }
}

/// The state of one walk.
struct Walk<R> {
    source: R,
    root_labels: BTreeSet<String>,
    seen: BTreeSet<String>,
    parent_ids: BTreeMap<String, String>,
    record_ids: BTreeSet<String>,
    paths: BTreeSet<String>,
    mounts: Vec<InsideMount>,
    issues: Vec<TreeIssue>,
}

/// The deepest mount: the bound of the Dart collector (lead decision L-24). Python stops near
/// depth 984 with a `RecursionError` and gives no verdict.
pub(crate) const MAX_DEPTH: usize = 900;

/// The legacy request limit is 1,024 inside files plus the root.
pub(crate) const MAX_DIRECTORY_FILES: usize = 1025;

/// One level of the walk: the mount whose components it visits (the root when `None`), its scope
/// key, pointer, depth and identity, and the next component to visit.
struct Frame {
    mount: Option<usize>,
    id: String,
    pointer: String,
    depth: usize,
    identity: Option<String>,
    next: usize,
}

/// Assemble and check the tree of the root contract at `root_path`. The root is the result of
/// `parse`. For each inside contract the shell sends `(reference, identity, bytes)`: the
/// reference as the mount writes it, the repository-relative path that the shell resolved it to,
/// and the bytes. The shell resolves each path, refuses a path outside the repository and never
/// leaves out the identity; this crate reads no file. An identity that differs from the
/// normalized reference is a symbolic link: the issue `Linked`. `NeedsTree::mounts` names the
/// first paths to send; `TreeError::missing_paths` names deeper paths that the shell must add.
/// Both entry points use the same walk to turn `NeedsTree` into a usable contract:
///
/// ```compile_fail
/// use archkeel_contract::{Contract, ParsedContract};
/// fn complete(parsed: ParsedContract) -> Contract {
///     match parsed {
///         ParsedContract::Complete(contract) => contract,
///         ParsedContract::NeedsTree(tree) => tree.contract,
///     }
/// }
/// ```
///
/// ```
/// use archkeel_contract::{parse, policy::assemble_tree};
/// let root = br#"{"schema_version": "3.14.0", "rules": [], "components": [{"id": "C-a",
///   "label": "a", "packages": ["p.a"], "responsibilities": ["Own a."],
///   "forbidden_responsibilities": [], "provenance": ["d.md"], "inside": "a.json"}]}"#;
/// let inside = br#"{"schema_version": "3.14.0", "components": [], "rules": []}"#;
/// let parsed = parse(root).unwrap();
/// let tree = assemble_tree("architecture-contract.json", parsed, &[("a.json", "a.json", inside)])
///     .unwrap();
/// assert_eq!(tree.mounts().len(), 1);
/// ```
pub fn assemble_tree(
    root_path: &str,
    root: ParsedContract,
    insides: &[(&str, &str, &[u8])],
) -> Result<ContractTree, TreeError> {
    let root_identity = identity(root_path).ok_or(TreeError::UnsafeRootPath)?;
    let sources = sources(&root_identity, insides)?;
    let tree = walk_tree(root, &root_identity, |path| sources.get(path).cloned())?;
    let mut unmounted: BTreeSet<&String> = sources.keys().collect();
    unmounted.remove(&root_identity);
    for mount in &tree.mounts {
        unmounted.remove(&mount.identity);
    }
    if !unmounted.is_empty() {
        let paths = unmounted.into_iter().cloned().collect();
        return Err(TreeError::Source(SourceProblem::Unmounted, paths));
    }
    Ok(tree)
}

/// Assemble a tree by asking for each inside contract during the walk.
/// The reader gives its resolved repository identity and bytes, or `None` if it cannot read it.
pub fn assemble_tree_from(
    root_path: &str,
    root: ParsedContract,
    source: impl FnMut(&str) -> Option<(String, Vec<u8>)>,
) -> Result<ContractTree, TreeError> {
    let root_identity = identity(root_path).ok_or(TreeError::UnsafeRootPath)?;
    walk_tree(root, &root_identity, source)
}

fn walk_tree<B: AsRef<[u8]>>(
    root: ParsedContract,
    root_identity: &str,
    source: impl FnMut(&str) -> Option<(String, B)>,
) -> Result<ContractTree, TreeError> {
    let root = match root {
        ParsedContract::Complete(contract) => contract,
        ParsedContract::NeedsTree(tree) => tree.contract,
    };
    let mut walk = Walk {
        source,
        root_labels: root.components.iter().map(|c| c.label.0.clone()).collect(),
        // Python also puts the root in `seen`; `active` always holds it, so a mount of the root is a
        // cycle first.
        seen: BTreeSet::new(),
        parent_ids: BTreeMap::new(),
        record_ids: record_ids(&root),
        paths: provenance_paths(&root),
        mounts: Vec::new(),
        issues: Vec::new(),
    };
    walk.paths.insert(root_identity.to_owned());
    walk.children(&root, root_identity);
    if !walk.issues.is_empty() {
        return Err(TreeError::Issues(walk.issues));
    }
    Ok(finish(root, walk.mounts, walk.paths, None))
}

/// The inputs by their repository path, with the resolved path that the shell sends. Each path
/// is safe and unique. The root path is in the map without bytes: a mount of the root is a cycle,
/// so its bytes are never read.
fn sources<'a>(
    root: &str,
    insides: &[(&str, &str, &'a [u8])],
) -> Result<BTreeMap<String, (String, &'a [u8])>, TreeError> {
    let mut map = BTreeMap::from([(root.to_owned(), (root.to_owned(), &[][..]))]);
    let (mut unsafe_paths, mut repeated) = (BTreeSet::new(), BTreeSet::new());
    for (path, resolved, bytes) in insides {
        match (identity(path), identity(resolved)) {
            (None, _) => {
                unsafe_paths.insert((*path).to_owned());
            }
            (_, None) => {
                unsafe_paths.insert((*resolved).to_owned());
            }
            (Some(key), Some(resolved)) => {
                if map.insert(key.clone(), (resolved, bytes)).is_some() {
                    repeated.insert(key);
                }
            }
        }
    }
    if !unsafe_paths.is_empty() {
        let paths = unsafe_paths.into_iter().collect();
        return Err(TreeError::Source(SourceProblem::Unsafe, paths));
    }
    if !repeated.is_empty() {
        let paths = repeated.into_iter().collect();
        return Err(TreeError::Source(SourceProblem::Duplicate, paths));
    }
    Ok(map)
}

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
        documents: None,
        holds: Vec::new(),
    }
}

impl<B: AsRef<[u8]>, R: FnMut(&str) -> Option<(String, B)>> Walk<R> {
    /// Load inside children with an explicit stack: depth
    /// first in the order of the components, a mount before its own mounts.
    fn children(&mut self, root: &Contract, root_identity: &str) {
        let mut active = BTreeSet::from([root_identity.to_owned()]);
        let mut stack = vec![Frame {
            mount: None,
            id: String::new(),
            pointer: String::new(),
            depth: 0,
            identity: None,
            next: 0,
        }];
        while let Some(frame) = stack.last_mut() {
            let owner = frame.mount.and_then(|index| self.mounts.get(index));
            let contract = owner.map_or(root, |mount| &mount.contract);
            let Some(parent) = contract.components.get(frame.next).cloned() else {
                let done = stack.pop().and_then(|item| item.identity);
                done.map(|identity| active.remove(&identity));
                continue;
            };
            let index = frame.next;
            frame.next += 1;
            let Some(reference) = &parent.inside else {
                continue;
            };
            let place = Place {
                pointer: format!("{}/components/{index}/inside", frame.pointer),
                parent_id: scope_key(&frame.id, &parent.label.0),
                path: reference.0.clone(),
            };
            let (owner_id, depth) = (frame.id.clone(), frame.depth + 1);
            if let Some(mount) = self.mount(&owner_id, &parent, place, depth, &active) {
                active.insert(mount.identity.clone());
                stack.push(Frame {
                    mount: Some(self.mounts.len()),
                    id: mount.parent_id.clone(),
                    pointer: mount.pointer.clone(),
                    depth,
                    identity: Some(mount.identity.clone()),
                    next: 0,
                });
                self.mounts.push(mount);
            }
        }
    }

    /// Check the reference before it is read.
    fn mount(
        &mut self,
        owner_id: &str,
        parent: &Component,
        place: Place,
        depth: usize,
        active: &BTreeSet<String>,
    ) -> Option<InsideMount> {
        self.paths.insert(place.path.clone());
        if depth > MAX_DEPTH {
            let reason = format!("the mount is deeper than {MAX_DEPTH} levels");
            self.issues
                .push(TreeIssue::new(IssueKind::TooDeep, &place, reason));
            return None;
        }
        let previous = self.parent_ids.get(&place.parent_id);
        let root_label = !owner_id.is_empty() && self.root_labels.contains(&place.parent_id);
        let elsewhere = previous.is_some_and(|location| *location != place.pointer);
        let kind = if root_label || elsewhere {
            Some((
                IssueKind::ParentIdCollision,
                "generated inside parent ID collision",
            ))
        } else if !safe(&place.path) {
            Some((IssueKind::UnsafePath, "unsafe repository path"))
        } else {
            None
        };
        if let Some((kind, reason)) = kind {
            self.issues.push(TreeIssue::new(kind, &place, reason));
            return None;
        }
        self.parent_ids
            .insert(place.parent_id.clone(), place.pointer.clone());
        self.read(owner_id, parent, place, active)
    }

    /// Read, parse, scope and record one inside contract.
    fn read(
        &mut self,
        owner_id: &str,
        parent: &Component,
        place: Place,
        active: &BTreeSet<String>,
    ) -> Option<InsideMount> {
        let key = identity(&place.path)?;
        if active.contains(&key) || !self.seen.insert(key.clone()) {
            let (kind, reason) = if active.contains(&key) {
                (IssueKind::Cycle, "reference cycle")
            } else {
                (IssueKind::DuplicateMount, "duplicate mount")
            };
            self.issues.push(TreeIssue::new(kind, &place, reason));
            return None;
        }
        let Some((resolved, bytes)) = (self.source)(&key) else {
            let reason = format!("no bytes for {key}");
            self.issues
                .push(TreeIssue::new(IssueKind::Missing, &place, reason));
            return None;
        };
        if resolved != key {
            let reason = format!("the path is a link to {resolved}");
            self.issues
                .push(TreeIssue::new(IssueKind::Linked, &place, reason));
            return None;
        }
        let bytes = bytes.as_ref();
        let contract = match parse_file(bytes) {
            Ok(contract) => contract,
            Err(error) => {
                let kind = IssueKind::Contract(error.kind);
                self.issues
                    .push(TreeIssue::new(kind, &place, error.message));
                return None;
            }
        };
        self.record_policy(&place, &contract);
        let scoped = scoped_contract(&place.parent_id, &contract);
        let ids = record_ids(&scoped);
        if let Some(collision) = ids.iter().find(|id| self.record_ids.contains(*id)) {
            let reason = format!("generated declaration ID collision: {collision}");
            self.issues.push(TreeIssue::new(
                IssueKind::DeclarationIdCollision,
                &place,
                reason,
            ));
            return None;
        }
        self.record_ids.extend(ids);
        Some(InsideMount {
            parent: parent.clone(),
            owner_id: owner_id.to_owned(),
            parent_id: place.parent_id,
            pointer: place.pointer,
            path: place.path,
            identity: key,
            contract: scoped,
            digest: contract.digest.clone(),
            canonical_digest: canonical_digest(&contract),
        })
    }

    /// Record an issue for root-only declarations; the mount stays.
    fn record_policy(&mut self, place: &Place, contract: &Contract) {
        let unsupported = unsupported_fields(contract);
        if !unsupported.is_empty() {
            let reason = format!(
                "unsupported non-empty declarations: {}",
                unsupported.join(", ")
            );
            let kind = IssueKind::UnsupportedDeclarations;
            self.issues.push(TreeIssue::new(kind, place, reason));
        }
        self.paths.extend(provenance_paths(contract));
    }
}
