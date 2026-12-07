// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind directory contract nodes to their repository paths and assemble the contract tree.

use std::collections::{BTreeMap, BTreeSet};

use crate::budgets::check_interface_budgets;
use crate::canonical::canonical_digest;
use crate::contract::{check_rule_components, rule_declaration_ids};
use crate::declarations::budgets;
use crate::document::Contract;
use crate::error::{invalid, ParseError, Parsed};
use crate::graph::check_declared_graph;
use crate::json::{field, read, Json};
use crate::model::{Component, ContractDigest, InsidePath, ItemId};
use crate::node::{NODE_FEATURES, NODE_FILE};
use crate::node6_bridge::{grants, provisional, surface, Surface};
use crate::node6_parse::{parse_node6, Node6, NODE6_SCHEMA};
use crate::node6_semantic::{check, holds, parts, Entry};
use crate::node_parse::parse_node_at;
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
    let bytes = reader
        .read(NODE_FILE)
        .map_err(|failure| read_error(NODE_FILE, failure))?
        .ok_or(TreeError::MissingRoot)?;
    let mut v6 = Vec::new();
    let root = parse_any(&bytes, true, NODE_FILE, &mut v6)
        .map_err(|error| node_error(NODE_FILE, error))?;
    let mut documents = BTreeMap::from([(NODE_FILE.to_owned(), root.clone())]);
    let digest = ContractDigest::of_bytes(&bytes);
    let located = locate(
        root.component,
        String::new(),
        NODE_FILE.to_owned(),
        digest.clone(),
        String::new(),
    );
    let mut nodes = vec![located];
    walk(reader, &mut nodes, &mut documents, &mut v6)?;
    resolve_v6(&mut nodes, &mut documents, &v6)?;
    let root_ids = rule_declaration_ids(root.declarations.as_ref(), &root.rules);
    check_references(&nodes, &root_ids)?;

    let files: BTreeMap<_, _> = nodes
        .iter()
        .map(|node| (node.file.clone(), node.digest.clone()))
        .collect();
    let mounts = mounts(&mut nodes);
    let root = Contract {
        version: NODE_FEATURES,
        schema: None,
        components: nodes
            .into_iter()
            .take(1)
            .map(|node| node.component)
            .collect(),
        rules: root.rules,
        declarations: root.declarations,
        digest,
        mount: None,
    };
    let mut paths = provenance_paths(&root);
    paths.extend(files.keys().cloned());
    let mut tree = finish(
        root,
        mounts,
        paths,
        Some(ContractRevision::from_digests(files)),
    );
    check_policy(tree.comparison()).map_err(|error| node_error(NODE_FILE, error))?;
    if v6.is_empty() {
        tree.directory_nodes = Some(documents);
    } else {
        let entries: Vec<Entry<'_>> = v6
            .iter()
            .map(|(file, node, _)| Entry { file, node })
            .collect();
        tree.holds = holds(&entries);
        tree.documents = Some(
            v6.into_iter()
                .map(|(file, _, document)| (file, document))
                .collect(),
        );
    }
    Ok(tree)
}

fn walk(
    reader: &impl TreeReader,
    nodes: &mut Vec<LocatedComponent>,
    documents: &mut BTreeMap<String, crate::Node>,
    v6: &mut Vec<(String, Node6, serde_json::Value)>,
) -> Result<(), TreeError> {
    let mut pending = Vec::new();
    if let Some(root) = nodes.first() {
        enqueue(reader, &mut pending, "", &root.key, 1)?;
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
            let node =
                parse_any(&bytes, false, &file, v6).map_err(|error| node_error(&file, error))?;
            let digest = ContractDigest::of_bytes(&bytes);
            documents.insert(file.clone(), node.clone());
            let located = locate(node.component, dir.path.clone(), file, digest, dir.owner);
            dir.owner = located.key.clone();
            nodes.push(located);
        }
        enqueue(reader, &mut pending, &dir.path, &dir.owner, dir.depth + 1)?;
    }
    Ok(())
}

/// Read a node of either marker. A marker-6 node is kept for the semantic checks and bridged to the
/// internal `Node` with its grants still open; `resolve_v6` closes them (AD-3405).
fn parse_any(
    bytes: &[u8],
    root: bool,
    file: &str,
    v6: &mut Vec<(String, Node6, serde_json::Value)>,
) -> Result<crate::Node, ParseError> {
    let marker = match read(bytes)? {
        Json::Object(object) => match field(&object, "schema") {
            Some(Json::Text(text)) => Some(text.clone()),
            _ => None,
        },
        _ => None,
    };
    if marker.as_deref() != Some(NODE6_SCHEMA) {
        return parse_node_at(bytes, root);
    }
    let node = parse_node6(bytes, root)?;
    let bridged = provisional(&node)?;
    // The document is the typed node, serialized: the normalized form of what the reader accepted.
    let document = serde_json::to_value(&node).map_err(|error| invalid(error.to_string()))?;
    v6.push((file.to_owned(), node, document));
    Ok(bridged)
}

/// Check the marker-6 nodes against each other (SM1 to SM3) and give each grant the permission of
/// its provider's surface.
fn resolve_v6(
    nodes: &mut [LocatedComponent],
    documents: &mut BTreeMap<String, crate::Node>,
    v6: &[(String, Node6, serde_json::Value)],
) -> Result<(), TreeError> {
    if v6.is_empty() {
        return Ok(());
    }
    if v6.len() != nodes.len() {
        return Err(node_error(
            NODE_FILE,
            invalid(
                "a marker-6 tree holds only marker-6 nodes; the export would lose the other nodes"
                    .to_owned(),
            ),
        ));
    }
    let entries: Vec<Entry<'_>> = v6
        .iter()
        .map(|(file, node, _)| Entry { file, node })
        .collect();
    check(&entries).map_err(|finding| node_error(&finding.file, invalid(finding.message)))?;
    let surfaces: BTreeMap<String, Surface> = v6
        .iter()
        .map(|(_, node, _)| {
            let own = parts(node);
            (own.id.to_owned(), surface(&own))
        })
        .collect();
    for (file, node, _) in v6 {
        let requires = grants(node, &surfaces).map_err(|error| node_error(file, error))?;
        if let Some(located) = nodes.iter_mut().find(|located| &located.file == file) {
            located.component.requires.clone_from(&requires);
        }
        if let Some(document) = documents.get_mut(file) {
            document.component.requires = requires;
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
) -> Result<(), TreeError> {
    let mut children = reader
        .child_dirs(parent)
        .map_err(|failure| read_error(parent, failure))?;
    children.sort_unstable();
    children.dedup();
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
    Ok(())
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
    let (facades, pairs) = declarations.map(budgets).unwrap_or_default();
    check_interface_budgets(components, rules, facades, pairs)?;
    if let Some(declarations) = declarations {
        if let Some(target) = &declarations.uml {
            check_declared_graph(
                components,
                rules,
                declarations,
                target,
                crate::graph::ComponentOrigin::Directory,
            )?;
        }
    }
    Ok(())
}

fn mounts(nodes: &mut [LocatedComponent]) -> Vec<InsideMount> {
    let branches: BTreeSet<_> = nodes
        .iter()
        .skip(1)
        .map(|node| node.owner.clone())
        .collect();
    for node in nodes.iter_mut() {
        if branches.contains(node.key.as_str()) {
            node.component.inside = node.component.path.clone().map(InsidePath);
        }
    }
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
                version: NODE_FEATURES,
                schema: None,
                components,
                rules: Vec::new(),
                declarations: None,
                digest: digest.clone(),
                mount: Some(node.key.clone()),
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
#[path = "directory_tree_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "directory_tree6_tests.rs"]
mod tests6;
