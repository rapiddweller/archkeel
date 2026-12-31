// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The semantic checks of a marker-6 tree, including unique names and grant targets. The grant
//! projection checks selectors against the provider surface. These checks give no verdict.

use std::collections::{BTreeMap, BTreeSet};

use crate::grammar::node::{DataType, EnumValue, Operation, Signature};
use crate::grammar::parse::NodeDocument;
use crate::grammar::parts::Parts;
pub(crate) use crate::grammar::parts::{parts, Entry};
use crate::grammar::projection::{held, LIFECYCLE_CAPABILITY};
use crate::grammar::signatures::Owner;

/// A declaration that this build reads but cannot check (AD-3405, projection table). A verdict must not rest on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hold {
    /// The slice that adds the check, for example `S8 signature conformity`.
    pub capability: &'static str,
    /// The component that declares the item.
    pub component: String,
    /// The declaration path for operations and methods, or the item name.
    pub item: String,
    /// The field of the marker-6 types, `Type.field`, that the projection drops.
    pub field: &'static str,
}

/// The first semantic finding: the file and the text for a person.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Finding {
    /// The file of the node that holds the finding.
    pub(crate) file: String,
    /// The text for a person, with the number of the rule.
    pub(crate) message: String,
}

fn first_repeat<'a>(names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let mut seen = BTreeSet::new();
    names.into_iter().find(|name| !seen.insert(*name))
}

fn signature_names(signature: Option<&Signature>) -> Option<&str> {
    first_repeat(
        signature?
            .parameters
            .iter()
            .map(|parameter| parameter.name.as_str()),
    )
}

fn repeat(component: &str, what: &str, name: Option<&str>) -> Result<(), String> {
    match name {
        Some(name) => Err(format!(
            "SM1 {what} {name:?} repeats in component {component:?}"
        )),
        None => Ok(()),
    }
}

/// SM1: names that must be unique inside one component.
fn unique_names(parts: &Parts<'_>) -> Result<(), String> {
    repeat(
        parts.id,
        "interface",
        first_repeat(parts.provides.iter().map(|i| i.id.as_str())),
    )?;
    repeat(
        parts.id,
        "type",
        first_repeat(parts.types.iter().map(DataType::name)),
    )?;
    repeat(
        parts.id,
        "constant",
        first_repeat(parts.constants.iter().map(|c| c.name.as_str())),
    )?;
    for interface in parts.provides {
        repeat(
            parts.id,
            "operation",
            first_repeat(interface.operations.0.iter().map(|o| o.name.as_str())),
        )?;
        for operation in &interface.operations.0 {
            repeat(
                parts.id,
                "parameter",
                signature_names(operation.signature.as_ref()),
            )?;
        }
    }
    for data in parts.types {
        repeat(
            parts.id,
            "method",
            first_repeat(data.methods().iter().map(|m| m.name.as_str())),
        )?;
        for method in data.methods() {
            repeat(
                parts.id,
                "parameter",
                signature_names(method.signature.as_ref()),
            )?;
        }
        match data {
            DataType::Record { fields, .. } => repeat(
                parts.id,
                "field",
                first_repeat(
                    fields
                        .iter()
                        .flat_map(|list| &list.0)
                        .map(|f| f.name.as_str()),
                ),
            )?,
            DataType::Enumeration { values, .. } => enumeration_names(&values.0, parts.id)?,
            DataType::External { .. } | DataType::Alias { .. } | DataType::Opaque { .. } => {}
        }
    }
    Ok(())
}

/// SM1 for the values of an enumeration and the fields of the values that carry fields.
fn enumeration_names(values: &[EnumValue], component: &str) -> Result<(), String> {
    let names = values.iter().map(|value| match value {
        EnumValue::Plain(name) => name.as_str(),
        EnumValue::Carrying(variant) => variant.name.as_str(),
    });
    repeat(component, "value", first_repeat(names))?;
    for variant in values.iter().filter_map(|value| match value {
        EnumValue::Carrying(variant) => Some(variant),
        EnumValue::Plain(_) => None,
    }) {
        repeat(
            component,
            "variant field",
            first_repeat(variant.fields.0.iter().map(|f| f.name.as_str())),
        )?;
    }
    Ok(())
}

/// The declarations of one component that carry content which no check reads yet.
struct Holds<'a> {
    component: &'a str,
    list: Vec<Hold>,
}

impl Holds<'_> {
    fn push(&mut self, capability: &'static str, field: &'static str, item: &str) {
        self.list.push(Hold {
            capability,
            component: self.component.to_owned(),
            item: item.to_owned(),
            field,
        });
    }

    /// A field that the projection drops is held; the projection table says which.
    fn field(&mut self, name: &'static str, present: bool, item: &str) {
        if let Some(capability) = held(name).filter(|_| present) {
            self.push(capability, name, item);
        }
    }

    /// A binding alone does not prove that the declared lifecycle matches the source.
    fn planned(&mut self, name: &'static str, planned: bool, item: &str) {
        if planned {
            self.push(LIFECYCLE_CAPABILITY, name, item);
        }
    }

    fn operation(&mut self, op: &Operation, item: &str) {
        self.field("Operation.async", op.is_async.is_some(), item);
        self.field("Operation.signature", op.signature.is_some(), item);
        self.field("Operation.errors", op.errors.is_some(), item);
    }
}

fn holds_of(parts: &Parts<'_>, has_consumer: bool) -> Vec<Hold> {
    let mut holds = Holds {
        component: parts.id,
        list: Vec::new(),
    };
    let planned = parts.lifecycle.is_some();
    for interface in parts.provides {
        holds.field(
            "Interface.uses",
            interface.uses.is_some(),
            interface.id.as_str(),
        );
        for op in &interface.operations.0 {
            holds.operation(
                op,
                &Owner::Interface(interface.id.as_str()).declaration(op.name.as_str()),
            );
        }
    }
    for data in parts.types {
        let name = data.name();
        // SM15 forbids all member access on an opaque type; hold until member conformity checks it.
        holds.field(
            "DataType.kind",
            matches!(data, DataType::Opaque { .. }) && has_consumer,
            name,
        );
        holds.field(
            "DataType.fields",
            matches!(
                data,
                DataType::Record {
                    fields: Some(_),
                    ..
                }
            ),
            name,
        );
        holds.field(
            "DataType.values",
            matches!(data, DataType::Enumeration { .. }),
            name,
        );
        for method in data.methods() {
            let item = Owner::Type(name).declaration(method.name.as_str());
            holds.field("DataType.methods", true, &item);
            holds.operation(method, &item);
        }
        holds.planned("DataType.lifecycle", planned || data.is_planned(), name);
    }
    for constant in parts.constants {
        let name = constant.name.as_str();
        holds.field("Constant.type", true, name);
        holds.planned(
            "Constant.lifecycle",
            planned || constant.lifecycle.is_some(),
            name,
        );
    }
    for grant in parts.requires {
        let item = format!("requires {}", grant.component.as_str());
        holds.field("Grant.obligation", grant.obligation.is_some(), &item);
        holds.field(
            "Grant.uses",
            grant.uses.is_some() || grant.types.is_some(),
            &format!("uses of {}", grant.component.as_str()),
        );
    }
    holds.list
}

/// The holds of every node of the tree.
pub(crate) fn holds(entries: &[Entry<'_>]) -> Vec<Hold> {
    let all: Vec<Parts<'_>> = entries.iter().map(|entry| parts(entry.node)).collect();
    let consumed: BTreeSet<&str> = all
        .iter()
        .flat_map(|node| node.requires.iter().map(|grant| grant.component.as_str()))
        .collect();
    all.iter()
        .flat_map(|node| holds_of(node, consumed.contains(node.id)))
        .collect()
}

/// SM2 for the grants of one component.
fn grant_targets(parts: &Parts<'_>, declared: &BTreeSet<&str>) -> Result<(), String> {
    let mut providers = BTreeSet::new();
    for grant in parts.requires {
        let provider = grant.component.as_str();
        if provider == parts.id {
            return Err(format!("SM2 component {:?} requires itself", parts.id));
        }
        if !providers.insert(provider) {
            return Err(format!(
                "SM2 two grants for provider {provider:?} in component {:?}",
                parts.id
            ));
        }
        if !declared.contains(provider) {
            return Err(format!(
                "SM2 component {:?} requires {provider:?}, which no node declares",
                parts.id
            ));
        }
    }
    Ok(())
}

/// SM20 to SM22: one node per directory, with disjoint ownership beside the code.
fn ownership(entries: &[Entry<'_>]) -> Result<(), Finding> {
    let mut seen: BTreeMap<&str, (&str, &str)> = BTreeMap::new();
    let mut explicit = BTreeMap::new();
    let mut implicit = Vec::new();
    let mut misplaced = Vec::new();
    for entry in entries {
        let dir = dir_of(entry.file);
        let id = parts(entry.node).id;
        if let Some((first, _)) = seen.insert(dir, (entry.file, id)) {
            return Err(Finding {
                file: entry.file.to_owned(),
                message: format!(
                    "SM20 {first:?} and {:?} share the directory {dir:?}",
                    entry.file
                ),
            });
        }
    }
    for entry in entries {
        let dir = dir_of(entry.file);
        let Some(paths) = parts(entry.node).owns else {
            implicit.push((dir, entry.file));
            continue;
        };
        for path in paths.iter().map(|p| p.as_str()) {
            if matches!(entry.node, NodeDocument::Child(_)) && !path_within_dir(dir, path, false) {
                misplaced.push((entry.file, dir, path));
                continue;
            }
            if let Some(first) = explicit.insert(path, entry.file) {
                return Err(overlap(entry.file, path, first, path));
            }
        }
    }
    if !misplaced.is_empty() {
        return Err(misplaced_ownership(misplaced, &seen));
    }
    // SM21: check all ancestors after indexing, independent of node order.
    for (path, file) in implicit
        .into_iter()
        .chain(explicit.iter().map(|(&p, &f)| (p, f)))
    {
        let mut current = Some(path);
        while let Some(prefix) = current {
            if let Some(&first) = explicit
                .get(prefix)
                .filter(|&&f| prefix != path || f != file)
            {
                return Err(overlap(file, path, first, prefix));
            }
            current = prefix.rsplit_once('/').map(|(parent, _)| parent);
        }
    }
    Ok(())
}

fn overlap(file: &str, path: &str, first: &str, prefix: &str) -> Finding {
    Finding {
        file: file.to_owned(),
        message: format!("SM21 ownership of {path:?} overlaps {prefix:?} in {first:?}"),
    }
}

fn dir_of(file: &str) -> &str {
    file.rsplit_once('/').map_or("", |(dir, _)| dir)
}

fn misplaced_ownership(
    mut misplaced: Vec<(&str, &str, &str)>,
    owners: &BTreeMap<&str, (&str, &str)>,
) -> Finding {
    misplaced.sort_unstable();
    let first_file = misplaced[0].0.to_owned();
    let many = misplaced.len() > 1;
    let lines: Vec<String> = misplaced
        .into_iter()
        .map(|(file, directory, path)| {
            let detail = destination_note(path, owners);
            let body = format!(
                "SM22 path {path:?} is outside the contract folder {directory:?}. {detail}"
            );
            if many {
                format!("{file}: {body}")
            } else {
                body
            }
        })
        .collect();
    Finding {
        file: first_file,
        message: lines.join("\n"),
    }
}

fn destination_note(path: &str, owners: &BTreeMap<&str, (&str, &str)>) -> String {
    if let Some((owner_file, owner_id)) = owners.get(path) {
        return format!(
            "Destination {path:?} already has contract {owner_file:?} (id {owner_id:?}); \
             separate owners require separate code folders."
        );
    }
    let parent = path.rsplit_once('/').map_or("", |(dir, _)| dir);
    if let Some((owner_file, owner_id)) = owners.get(parent) {
        let where_ = if parent.is_empty() {
            "repository root".to_owned()
        } else {
            format!("parent folder {parent:?}")
        };
        return format!(
            "The {where_} already has contract {owner_file:?} (id {owner_id:?}); \
             if {path:?} is a file, separate owners require separate code folders."
        );
    }
    "Put the contract into the folder of that code.".to_owned()
}

/// True when repository-relative `raw` stays at or inside `dir` (or strictly inside `dir/` for files).
fn path_within_dir(dir: &str, raw: &str, strictly_inside: bool) -> bool {
    if dir.is_empty() || raw.starts_with('/') || raw.split('/').any(|part| part == "..") {
        return false;
    }
    let dir_parts: Vec<&str> = dir
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    let path_parts: Vec<&str> = raw
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if dir_parts.is_empty() || !path_parts.starts_with(&dir_parts) {
        return false;
    }
    !strictly_inside || path_parts.len() > dir_parts.len()
}

/// Every child `scan.roots` and `scan.tsconfig` entry uses the one repository-relative convention
/// and must stay inside the child component's own directory.
fn child_scan_scope(entries: &[Entry<'_>]) -> Result<(), Finding> {
    for entry in entries {
        let NodeDocument::Child(child) = entry.node else {
            continue;
        };
        let Some(scan) = &child.scan else {
            continue;
        };
        let dir = entry
            .file
            .rsplit_once('/')
            .map_or("", |(directory, _)| directory);
        for root in &scan.roots.0 {
            if !path_within_dir(dir, root.as_str(), false) {
                return Err(Finding {
                    file: entry.file.to_owned(),
                    message: format!(
                        "scan.roots entry {:?} lies outside component directory {dir:?}: \
                         scan.roots are repository-relative and must stay inside {dir}/",
                        root.as_str()
                    ),
                });
            }
        }
        if let Some(tsconfig) = &scan.tsconfig {
            if !path_within_dir(dir, tsconfig.as_str(), true) {
                return Err(Finding {
                    file: entry.file.to_owned(),
                    message: format!(
                        "scan.tsconfig {:?} lies outside component directory {dir:?}: \
                         scan.tsconfig is repository-relative and must stay inside {dir}/",
                        tsconfig.as_str()
                    ),
                });
            }
        }
    }
    Ok(())
}

/// SM17: a planned component cannot publish a module port.
fn planned_ports(parts: &Parts<'_>) -> Result<(), String> {
    if let (Some(_), Some(module)) = (parts.lifecycle, parts.modules.first()) {
        return Err(format!(
            "SM17 planned component {:?} cannot publish module {:?}. Remove the port or implement the component.",
            parts.id, module.as_str()
        ));
    }
    Ok(())
}

/// Check the semantic rules SM1, SM2, SM6, SM8, SM15, SM17 and SM20 to SM22 on the whole tree.
pub(crate) fn check(entries: &[Entry<'_>]) -> Result<(), Finding> {
    ownership(entries)?;
    child_scan_scope(entries)?;
    let all: Vec<(&str, Parts<'_>)> = entries
        .iter()
        .map(|entry| (entry.file, parts(entry.node)))
        .collect();
    let component_ids = all.iter().map(|(_, p)| p.id).collect();
    let declared = crate::grammar::references::declared(&all);
    for (file, p) in &all {
        unique_names(p)
            .and_then(|()| planned_ports(p))
            .and_then(|()| grant_targets(p, &component_ids))
            .and_then(|()| crate::grammar::references::check(p, &declared))
            .map_err(|message| Finding {
                file: (*file).to_owned(),
                message,
            })?;
    }
    Ok(())
}
