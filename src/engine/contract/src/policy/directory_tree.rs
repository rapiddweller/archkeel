// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind directory contract nodes to their repository paths and assemble the contract tree.

use std::collections::{BTreeMap, BTreeSet};

use crate::canonical::canonical_digest;
use crate::contract::{check_rule_components, rule_declaration_ids};
use crate::document::Contract;
use crate::error::{invalid, ParseError, Parsed};
use crate::grammar::parse::{parse_node_document, NodeDocument};
use crate::grammar::projection::{grants, project, surface, NodeRead, Surface};
use crate::grammar::semantic::{check, holds, parts, Entry};
use crate::graph::check_declared_graph;
use crate::model::{Component, ContractDigest, ItemId};
use crate::node::NODE_FILE;
use crate::policy::reference::safe;
use crate::policy::scope::{provenance_paths, scope_key};
use crate::policy::tree::{finish, ContractTree, InsideMount, MAX_DEPTH, MAX_DIRECTORY_FILES};
use crate::policy::{ContractRevision, ReadFailure, TreeError, TreeReader};

struct Directory {
    path: String,
    depth: usize,
    /// The mount key of the nearest ancestor with a node.
    owner: String,
}

struct LocatedComponent {
    component: Component,
    file: String,
    digest: ContractDigest,
    /// These keys join mounts in the existing tree. They never qualify a component ID.
    owner: String,
    key: String,
}

/// Read and validate a directory contract tree. The revision covers only the node files read.
pub fn assemble_directory_tree(reader: &impl TreeReader) -> Result<ContractTree, TreeError> {
    #[cfg(feature = "test-parse-count")]
    crate::contract::count_assembly();
    let bytes = reader
        .read(NODE_FILE)
        .map_err(|failure| read_error(NODE_FILE, failure))?
        .ok_or(TreeError::MissingRoot)?;
    let mut documents = Vec::new();
    let root = parse_node(&bytes, true, NODE_FILE, &mut documents)
        .map_err(|error| node_error(NODE_FILE, error))?;
    let digest = ContractDigest::of_bytes(&bytes);
    let located = locate(
        root.component,
        String::new(),
        NODE_FILE.to_owned(),
        digest.clone(),
        String::new(),
    );
    let mut nodes = vec![located];
    let excluded = excluded(&documents);
    let skipped = walk(reader, &mut nodes, &mut documents, &excluded)?;
    resolve_grants(&mut nodes, &documents)?;
    let root_ids = rule_declaration_ids(root.declarations.as_ref(), &root.rules);
    check_references(&nodes, &root_ids)?;

    let files: BTreeMap<_, _> = nodes
        .iter()
        .map(|node| (node.file.clone(), node.digest.clone()))
        .collect();
    let mounts = mounts(&mut nodes);
    let root = Contract {
        components: nodes
            .into_iter()
            .take(1)
            .map(|node| node.component)
            .collect(),
        contract_mode: root.contract_mode,
        rules: root.rules,
        declarations: root.declarations,
        digest,
        signatures: Vec::new(),
        declared_types: Vec::new(),
        declared_constants: Vec::new(),
    };
    let mut paths = provenance_paths(&root, false);
    paths.extend(files.keys().cloned());
    let mut tree = finish(
        root,
        mounts,
        paths,
        Some(ContractRevision::from_digests(files)),
    );
    check_policy(tree.comparison()).map_err(|error| node_error(NODE_FILE, error))?;
    let entries: Vec<Entry<'_>> = documents
        .iter()
        .map(|(file, node, _)| Entry { file, node })
        .collect();
    tree.holds = holds(&entries);
    tree.signatures = crate::grammar::projection::declared_signatures(&entries);
    tree.declared_types = crate::grammar::projection::declared_types(&entries);
    tree.declared_constants = crate::grammar::projection::declared_constants(&entries);
    // The contract that Eval reads carries them, so the Model can relate them.
    tree.comparison.signatures.clone_from(&tree.signatures);
    tree.comparison
        .declared_types
        .clone_from(&tree.declared_types);
    tree.comparison
        .declared_constants
        .clone_from(&tree.declared_constants);
    tree.excluded = excluded.into_iter().collect();
    tree.skipped_node_files = skipped;
    tree.documents = documents
        .into_iter()
        .map(|(file, _, document)| (file, document))
        .collect();
    Ok(tree)
}

fn walk(
    reader: &impl TreeReader,
    nodes: &mut Vec<LocatedComponent>,
    documents: &mut Vec<(String, NodeDocument, serde_json::Value)>,
    excluded: &BTreeSet<String>,
) -> Result<usize, TreeError> {
    let mut pending = Vec::new();
    let mut skipped = 0;
    if let Some(root) = nodes.first() {
        skipped += enqueue(reader, &mut pending, "", &root.key, 1, excluded)?;
    }
    while let Some(mut dir) = pending.pop() {
        let file = format!("{}/{NODE_FILE}", dir.path);
        let bytes = reader
            .read(&file)
            .map_err(|failure| read_error(&file, failure))?;
        if let Some(bytes) = bytes {
            if nodes.len() == MAX_DIRECTORY_FILES {
                return Err(read_error(&file, ReadFailure::TooMany));
            }
            let node = parse_node(&bytes, false, &file, documents)
                .map_err(|error| node_error(&file, error))?;
            let digest = ContractDigest::of_bytes(&bytes);
            let located = locate(node.component, dir.path.clone(), file, digest, dir.owner);
            dir.owner = located.key.clone();
            nodes.push(located);
        }
        skipped += enqueue(
            reader,
            &mut pending,
            &dir.path,
            &dir.owner,
            dir.depth + 1,
            excluded,
        )?;
    }
    Ok(skipped)
}

/// Read one marker-6 node. It is kept for the semantic checks and read as a component with its grants still
/// open; `resolve_grants` closes them (AD-3405). Another marker is refused by the typed reader.
fn parse_node(
    bytes: &[u8],
    root: bool,
    file: &str,
    documents: &mut Vec<(String, NodeDocument, serde_json::Value)>,
) -> Result<NodeRead, ParseError> {
    let node = parse_node_document(bytes, root)?;
    let read = project(&node)?;
    // The document is the typed node, serialized: the normalized form of what the reader accepted.
    let document = serde_json::to_value(&node).map_err(|error| invalid(error.to_string()))?;
    documents.push((file.to_owned(), node, document));
    Ok(read)
}

/// Check the marker-6 nodes against each other (SM1 to SM3) and give each grant the permission of
/// its provider's surface.
fn resolve_grants(
    nodes: &mut [LocatedComponent],
    documents: &[(String, NodeDocument, serde_json::Value)],
) -> Result<(), TreeError> {
    let entries: Vec<Entry<'_>> = documents
        .iter()
        .map(|(file, node, _)| Entry { file, node })
        .collect();
    check(&entries).map_err(|finding| node_error(&finding.file, invalid(finding.message)))?;
    let surfaces: BTreeMap<String, Surface> = documents
        .iter()
        .map(|(_, node, _)| {
            let own = parts(node);
            (own.id.to_owned(), surface(&own))
        })
        .collect();
    for (file, node, _) in documents {
        let requires = grants(node, &surfaces).map_err(|error| node_error(file, error))?;
        if let Some(located) = nodes.iter_mut().find(|located| &located.file == file) {
            located.component.requires = requires;
        }
    }
    Ok(())
}

fn locate(
    component: Component,
    dir: String,
    file: String,
    digest: ContractDigest,
    owner: String,
) -> LocatedComponent {
    let key = scope_key(&owner, component.label.as_text());
    let component = component.in_directory(&dir);
    LocatedComponent {
        component,
        file,
        digest,
        owner,
        key,
    }
}

fn enqueue(
    reader: &impl TreeReader,
    pending: &mut Vec<Directory>,
    parent: &str,
    owner: &str,
    depth: usize,
    excluded: &BTreeSet<String>,
) -> Result<usize, TreeError> {
    let mut children = reader
        .child_dirs(parent)
        .map_err(|failure| read_error(parent, failure))?;
    children.sort_unstable();
    children.dedup();
    let mut skipped = 0;
    let mut kept = Vec::with_capacity(children.len());
    for path in children {
        if excluded.contains(&path) {
            skipped += usize::from(excluded_node(reader, &path)?);
        } else {
            kept.push(path);
        }
    }
    let children = kept;
    for path in children.into_iter().rev() {
        if !is_direct_child(parent, &path) {
            return Err(read_error(&path, ReadFailure::Escape));
        }
        if depth > MAX_DEPTH {
            return Err(TreeError::TooDeep { path });
        }
        pending.push(Directory {
            path,
            depth,
            owner: owner.to_owned(),
        });
    }
    Ok(skipped)
}

/// Whether an excluded directory holds a node file that the walk skips. A FOREIGN root contract (a fixture, a
/// golden repository) is skipped and counted; a child node of THIS tree is a component boundary, and the run
/// is refused by its name: an exclude must never remove architecture. An unreadable node is refused too.
fn excluded_node(reader: &impl TreeReader, directory: &str) -> Result<bool, TreeError> {
    let file = format!("{directory}/{NODE_FILE}");
    let Some(bytes) = reader
        .read(&file)
        .map_err(|failure| read_error(&file, failure))?
    else {
        return Ok(false);
    };
    let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
    let foreign = value.as_object().is_some_and(|object| {
        object.contains_key("rules")
            || object.contains_key("declarations")
            || object
                .get("scan")
                .and_then(serde_json::Value::as_object)
                .is_some_and(|scan| scan.contains_key("exclude"))
    });
    if foreign {
        return Ok(true);
    }
    let id = value["id"]
        .as_str()
        .unwrap_or("(unreadable node)")
        .to_owned();
    Err(TreeError::ExcludeHidesComponent {
        path: directory.to_owned(),
        id,
    })
}

/// The directories that the root `scan.exclude` takes out of the node walk. The code scan does not read this list.
fn excluded(documents: &[(String, NodeDocument, serde_json::Value)]) -> BTreeSet<String> {
    match documents.first() {
        Some((_, NodeDocument::Root(root), _)) => root
            .scan
            .iter()
            .filter_map(|scan| scan.exclude.as_ref())
            .flat_map(|paths| paths.0.iter().map(|path| path.as_str().to_owned()))
            .collect(),
        _ => BTreeSet::new(),
    }
}

fn is_direct_child(parent: &str, path: &str) -> bool {
    let name = match path.rsplit_once('/') {
        Some((actual_parent, name)) if actual_parent == parent => name,
        None if parent.is_empty() => path,
        _ => return false,
    };
    !name.is_empty() && safe(path)
}

fn check_references(nodes: &[LocatedComponent], root_ids: &[&ItemId]) -> Result<(), TreeError> {
    let component_ids = nodes
        .iter()
        .map(|node| (node.component.id.as_text(), node.file.as_str()));
    let mut ids = BTreeMap::new();
    for (id, path) in component_ids {
        save_id(&mut ids, id, path)?;
    }
    for node in nodes {
        for requirement in node.component.requires.iter().flatten() {
            let id = requirement.component.as_text();
            if id == node.component.id.as_text() {
                return Err(TreeError::SelfDependency {
                    path: node.file.clone(),
                    id: id.to_owned(),
                });
            }
            if !ids.contains_key(id) {
                return Err(TreeError::UnknownReference {
                    path: node.file.clone(),
                    id: id.to_owned(),
                });
            }
        }
    }
    for id in root_ids {
        save_id(&mut ids, id.as_text(), NODE_FILE)?;
    }
    Ok(())
}

fn save_id<'a>(
    ids: &mut BTreeMap<&'a str, &'a str>,
    id: &'a str,
    path: &'a str,
) -> Result<(), TreeError> {
    if let Some(first) = ids.insert(id, path) {
        return Err(TreeError::DuplicateId {
            id: id.to_owned(),
            first_path: first.to_owned(),
            second_path: path.to_owned(),
        });
    }
    Ok(())
}

fn check_policy(contract: &Contract) -> Parsed<()> {
    let components = &contract.components;
    let rules = &contract.rules;
    let declarations = contract.declarations.as_ref();
    check_rule_components(components, rules)?;
    if let Some(declarations) = declarations {
        if let Some(target) = &declarations.uml {
            check_declared_graph(components, rules, declarations, target)?;
        }
    }
    Ok(())
}

fn mounts(nodes: &mut [LocatedComponent]) -> Vec<InsideMount> {
    let mut groups = BTreeMap::<&str, Vec<Component>>::new();
    for node in nodes.iter().skip(1) {
        groups
            .entry(&node.owner)
            .or_default()
            .push(node.component.clone());
    }
    nodes
        .iter()
        .filter_map(|node| {
            let components = groups.remove(node.key.as_str())?;
            let digest = node.digest.clone();
            let contract = Contract {
                components,
                contract_mode: None,
                rules: Vec::new(),
                declarations: None,
                digest: digest.clone(),
                signatures: Vec::new(),
                declared_types: Vec::new(),
                declared_constants: Vec::new(),
            };
            Some(InsideMount {
                parent: node.component.clone(),
                owner_id: node.owner.clone(),
                parent_id: node.key.clone(),
                pointer: String::new(),
                path: node.file.clone(),
                identity: node.file.clone(),
                canonical_digest: canonical_digest(&contract),
                digest,
                contract,
            })
        })
        .collect()
}

fn read_error(path: &str, failure: ReadFailure) -> TreeError {
    TreeError::Read {
        path: path.to_owned(),
        failure,
    }
}

fn node_error(path: &str, error: ParseError) -> TreeError {
    TreeError::Node {
        path: path.to_owned(),
        error,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/policy/directory_tree_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../tests/unit/policy/directory_tree_exclude_tests.rs"]
mod exclude_tests;
#[cfg(test)]
#[path = "../../tests/unit/policy/directory_tree_semantic_tests.rs"]
mod semantic_tests;
