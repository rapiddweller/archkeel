// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Make a usable contract from the bounded scan reader or from supplied harness bytes
//! (AD-366, AD-379, AD-2621). The scan checks one tree before collection. The harness
//! can ask for missing paths. Neither path uses a partial tree.

use std::collections::BTreeMap;

#[cfg(any(test, feature = "harness"))]
use archkeel_contract::policy::assemble_tree;
use archkeel_contract::policy::{
    assemble_directory_tree, assemble_tree_from, ContractTree, TreeError, TreeReader,
};
use archkeel_contract::{
    head_of, kind_of, uml_target_id, Contract, Hold, ParsedContract, RuleKind,
};
use archkeel_model::{Need, Needs, Reason, UmlDeclared, UmlGap, UmlPart, UmlTarget, Unsupported};

/// The most inside contracts of one request. The reference engine has no bound (AD-379).
pub(crate) const MAX_INSIDE_FILES: usize = 1024;
/// The most bytes of all inside contracts of one request. The reference engine has no bound.
#[cfg(any(test, feature = "harness"))]
pub(crate) const MAX_INSIDE_BYTES: usize = 64 << 20;

/// One inside contract that the shell read: the reference as the mount writes it, the
/// repository-relative path that the shell resolved it to, and the bytes.
#[derive(Clone, Debug)]
#[cfg(any(test, feature = "harness"))]
pub(crate) struct InsideFile {
    pub(crate) reference: String,
    pub(crate) identity: String,
    pub(crate) bytes: Vec<u8>,
}

/// The root contract at its repository path and the inside contracts that the shell sends.
#[derive(Clone, Debug)]
pub(crate) struct ContractInput {
    pub(crate) path: String,
    pub(crate) bytes: Vec<u8>,
    #[cfg(any(test, feature = "harness"))]
    pub(crate) insides: Vec<InsideFile>,
}

/// The contract of a linked scan, or the inside files of a harness request.
pub(crate) enum RunTree {
    Prepared(Box<Usable>),
    #[cfg(any(test, feature = "harness"))]
    Supplied(Vec<InsideFile>),
}

#[cfg(test)]
impl ContractInput {
    /// A root contract at `architecture-contract.json` without inside contracts.
    pub(crate) fn root(bytes: Vec<u8>) -> ContractInput {
        ContractInput {
            path: "architecture-contract.json".to_owned(),
            bytes,
            insides: Vec::new(),
        }
    }
}

/// What the engine knows of the contract.
#[derive(Debug)]
pub(crate) enum ContractState {
    /// Parsed, and assembled when it mounts inside contracts: the id and kind of each rule of the
    /// tree.
    Parsed(BTreeMap<String, RuleKind>),
    /// The root mounts inside contracts that the shell has not sent: their repository paths.
    Missing(Vec<String>),
    /// The bytes are not a valid contract, or the tree has a named error.
    Refused(String),
    /// The contract names a retired field or rule.
    Retired(String),
}

impl From<TreeError> for ContractState {
    fn from(error: TreeError) -> Self {
        if error.is_retired() {
            return Self::Retired(format!("inside-contract tree: {error}"));
        }
        match error.missing_paths() {
            Some(paths) if !paths.is_empty() => Self::Missing(paths),
            _ => Self::Refused(format!("inside-contract tree: {error}")),
        }
    }
}

/// A contract that the core can use: the root, the rules of its inside contracts and the
/// assembled tree, from which the model makes one model for each contract (AD-385).
#[derive(Debug)]
pub(crate) struct Usable {
    pub(crate) root: Contract,
    /// The assembled tree of a root that mounts inside contracts.
    pub(crate) tree: Option<ContractTree>,
    /// The scoped id and kind of each rule of each mount, in the order of the mounts.
    pub(crate) inside: Vec<(String, RuleKind)>,
    /// The UML target row input when a contract of the tree has `declarations.uml`.
    pub(crate) uml: Option<UmlTarget>,
    /// What a marker-6 contract declares and no check reads yet. Each becomes a named UNKNOWN (S6a).
    pub(crate) holds: Vec<Hold>,
    /// True for a marker-6 directory contract: the model owns modules by directory (S5a).
    pub(crate) directories: bool,
    /// The path and digest of each node file of a marker-6 tree, children included. The frame binds them
    /// independently of how the model reads the tree (Codex #2496).
    pub(crate) node_files: Vec<(String, String)>,
    /// The rules of the contract that this scan does not judge, each with the reason. Each is UNKNOWN in the frame.
    pub(crate) withheld: Vec<(String, String)>,
    /// What the frame states about the domain of the scan (a part that excludes a nested part).
    pub(crate) notes: Vec<(&'static str, String)>,
}

impl Usable {
    pub(crate) fn collection_intent(&self) -> Vec<&Contract> {
        std::iter::once(&self.root)
            .chain(
                self.tree
                    .iter()
                    .flat_map(|tree| tree.mounts().iter().map(|mount| mount.contract())),
            )
            .collect()
    }

    /// The scoped rules of the validated contract tree.
    pub(crate) fn state(&self) -> ContractState {
        let rules = self
            .root
            .rules()
            .iter()
            .map(|rule| (head_of(rule).id().as_text().to_owned(), kind_of(rule)))
            .chain(self.inside.iter().cloned())
            .collect();
        ContractState::Parsed(rules)
    }

    /// The rationale of each rule in the validated tree, keyed by its scoped id.
    pub(crate) fn rationales(&self) -> std::collections::BTreeMap<String, String> {
        std::iter::once(&self.root)
            .chain(
                self.tree
                    .iter()
                    .flat_map(|tree| tree.mounts().iter().map(|mount| mount.contract())),
            )
            .flat_map(|contract| contract.rules())
            .map(|rule| {
                let head = head_of(rule);
                (head.id().as_text().to_owned(), head.rationale().clone())
            })
            .collect()
    }

    /// What the run of this contract tree needs beyond the module and import facts (AD-512).
    /// This is the one owner of the needs of a run: a new reason is one more `Need`.
    pub(crate) fn needs(&self) -> Needs {
        let target = matches!(self.uml, Some(UmlTarget::Compare(_)));
        // The kinds of the rules of every contract of the tree.
        let kinds: Vec<RuleKind> = self
            .root
            .rules()
            .iter()
            .map(archkeel_contract::kind_of)
            .chain(self.inside.iter().map(|(_, kind)| *kind))
            .collect();
        let published = kinds.contains(&RuleKind::UnusedPublic);
        Needs::from_reasons(
            target
                .then_some(Need::UmlTarget)
                .into_iter()
                .chain(published.then_some(Need::UnusedPublic)),
        )
    }
}

/// The state of the contract input, and the contract when the core can use it.
#[cfg(test)]
pub(crate) fn answer(input: ContractInput) -> (ContractState, Option<Usable>) {
    match load(&input) {
        Ok(usable) => (usable.state(), Some(usable)),
        Err(state) => (state, None),
    }
}

/// Load the root and the inside files supplied with the request.
#[cfg(any(test, feature = "harness"))]
pub(crate) fn load(input: &ContractInput) -> Result<Usable, ContractState> {
    if let Err(message) = bounded(&input.insides) {
        return Err(ContractState::Refused(message));
    }
    let parsed = match archkeel_contract::parse(&input.bytes) {
        Ok(parsed) => parsed,
        Err(error) => {
            let state = if error.is_retired() {
                ContractState::Retired(error.message)
            } else {
                ContractState::Refused(error.message)
            };
            return Err(state);
        }
    };
    match parsed {
        ParsedContract::Complete(contract) if input.insides.is_empty() => Ok(standalone(contract)),
        // A root with mounts, or a complete root with files that it does not mount (`Unmounted`).
        parsed => tree(input, parsed),
    }
}

/// Load each contract of a scan once. The caller supplies the bounded repository reader.
pub(crate) fn scan_tree(
    path: &str,
    bytes: &[u8],
    read: impl FnMut(&str) -> Option<(String, Vec<u8>)>,
) -> Result<Usable, String> {
    match archkeel_contract::parse(bytes).map_err(|error| error.message)? {
        ParsedContract::Complete(contract) => Ok(standalone(contract)),
        parsed => assemble_tree_from(path, parsed, read)
            .map(usable)
            .map_err(|error| match error.missing_paths() {
                Some(paths) if !paths.is_empty() => missing_reason(&paths),
                _ => format!("inside-contract tree: {error}"),
            }),
    }
}

fn standalone(root: Contract) -> Usable {
    let uml = uml_target(&root, std::iter::empty());
    Usable {
        root,
        tree: None,
        inside: Vec::new(),
        uml,
        holds: Vec::new(),
        directories: false,
        node_files: Vec::new(),
        withheld: Vec::new(),
        notes: Vec::new(),
    }
}

/// The count and size bounds of the inside contracts, checked before any parse.
#[cfg(any(test, feature = "harness"))]
fn bounded(insides: &[InsideFile]) -> Result<(), String> {
    if insides.len() > MAX_INSIDE_FILES {
        return Err(format!(
            "the request carries {} inside contracts; the core reads at most {MAX_INSIDE_FILES}",
            insides.len()
        ));
    }
    let total = insides
        .iter()
        .fold(0usize, |sum, file| sum.saturating_add(file.bytes.len()));
    if total > MAX_INSIDE_BYTES {
        return Err(format!(
            "the inside contracts hold {total} bytes; the core reads at most {MAX_INSIDE_BYTES}"
        ));
    }
    Ok(())
}

/// Assemble the tree, or the state that names why no tree exists.
#[cfg(any(test, feature = "harness"))]
fn tree(input: &ContractInput, parsed: ParsedContract) -> Result<Usable, ContractState> {
    let files: Vec<(&str, &str, &[u8])> = input
        .insides
        .iter()
        .map(|file| {
            (
                file.reference.as_str(),
                file.identity.as_str(),
                file.bytes.as_slice(),
            )
        })
        .collect();
    assemble_tree(&input.path, parsed, &files)
        .map(usable)
        .map_err(ContractState::from)
}

/// The contract of a marker-6 directory tree, as Eval reads it: one flat contract that holds every
/// component, so no mount and no domain exist. Its holds travel with it. The v6 document stays in the
/// tree; this is the derived projection (AD-3405).
pub(crate) fn directory_usable(tree: &ContractTree) -> Usable {
    let root = tree.flat_contract();
    Usable {
        uml: uml_target(&root, std::iter::empty()),
        root,
        tree: None,
        inside: Vec::new(),
        holds: tree.holds().clone(),
        directories: true,
        node_files: tree
            .revision()
            .iter()
            .flat_map(|revision| revision.files())
            .map(|(path, digest)| (path.clone(), digest.as_text().to_owned()))
            .collect(),
        withheld: Vec::new(),
        notes: Vec::new(),
    }
}

/// True when the contract bytes are a marker-6 node: the contract is a directory tree, not a flat file.
pub(crate) fn is_directory(bytes: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(bytes)
        .ok()
        .and_then(|value| {
            value
                .get("schema")
                .and_then(|schema| schema.as_str().map(str::to_owned))
        })
        .is_some_and(|schema| schema == archkeel_contract::NODE6_SCHEMA)
}

/// Read a marker-6 directory contract through the bounded repository reader, as a scan does.
///
/// A configuration in the repository root reads the whole tree. A configuration in a directory reads the part
/// that the tree mounts there: its components, and the rules that it judges (`part`).
pub(crate) fn directory_tree(reader: &impl TreeReader, config_dir: &str) -> Result<Usable, String> {
    let tree =
        assemble_directory_tree(reader).map_err(|error| format!("directory contract: {error}"))?;
    let mut usable = directory_usable(&tree);
    if config_dir.is_empty() {
        return Ok(usable);
    }
    let parts = crate::part::parts_of(&tree, reader)?;
    let index = crate::part::part_at(&parts, config_dir)?;
    let restricted = crate::part::restrict(&tree, &parts, index)?;
    usable.root = restricted.contract;
    usable.withheld = restricted.withheld;
    usable.notes = restricted.notes;
    usable.uml = uml_target(&usable.root, std::iter::empty());
    let kept: Vec<&str> = usable
        .root
        .components()
        .iter()
        .map(|c| c.id().as_text())
        .collect();
    usable
        .holds
        .retain(|hold| kept.contains(&hold.component.as_str()));
    Ok(usable)
}

fn usable(tree: ContractTree) -> Usable {
    let inside = tree
        .mounts()
        .iter()
        .flat_map(|mount| mount.contract().rules())
        .map(|rule| (head_of(rule).id().as_text().to_owned(), kind_of(rule)))
        .collect();
    let mounts = tree.mounts().iter().map(|mount| mount.contract());
    let uml = uml_target(tree.root(), mounts);
    Usable {
        root: tree.root().clone(),
        inside,
        uml,
        holds: Vec::new(),
        directories: false,
        node_files: Vec::new(),
        withheld: Vec::new(),
        notes: Vec::new(),
        tree: Some(tree),
    }
}

/// The input of the one UML target row of a tree: the reference engine names one target for the
/// declared intent of all its contracts (AD-470). The core compares the targets of the root and of
/// each mount as one declared intent (AD-526). `None` when no contract has `declarations.uml`.
fn uml_target<'a>(
    root: &'a Contract,
    mounts: impl IntoIterator<Item = &'a Contract>,
) -> Option<UmlTarget> {
    let target = |contract: &'a Contract| contract.declarations().as_ref()?.uml().as_ref();
    let part = |mount: Option<usize>, contract: &'a Contract| {
        target(contract).map(|found| UmlPart {
            mount,
            target: found.clone(),
        })
    };
    let parts: Vec<UmlPart> = std::iter::once(part(None, root))
        .chain(
            mounts
                .into_iter()
                .enumerate()
                .map(|(at, contract)| part(Some(at), contract)),
        )
        .flatten()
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

/// The reason of a contract state that names a gap, for the rules of the frame.
pub(crate) fn missing_reason(paths: &[String]) -> String {
    format!(
        "{}: {}",
        Reason::Unsupported(Unsupported::InsideTree),
        paths.join(", ")
    )
}

/// The UML target row of a tree with `declarations.uml` in any of its contracts, at `path`: its
/// id and its input (AD-470, AD-494).
pub(crate) fn uml_row(contract: Option<&Usable>, path: &str) -> Option<(String, UmlTarget)> {
    let target = contract?.uml.clone()?;
    Some((uml_target_id(path).as_text().to_owned(), target))
}

#[cfg(test)]
#[path = "contract_tests.rs"]
mod tests;
