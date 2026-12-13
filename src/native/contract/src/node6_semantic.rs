// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The semantic checks of a marker-6 tree that need more than one file (frozen grammar, SM1 to SM3):
//! names are unique where the grammar says so; a grant names a declared component, once; `through`
//! resolves to an operation that the provider declares. These checks read the contract only. They
//! give no verdict: only Eval decides.

use std::collections::{BTreeMap, BTreeSet};

use crate::node6::{DataType, EnumValue, Operation, Signature};
use crate::node6_parse::Node6;
use crate::node6_parts::Parts;
pub(crate) use crate::node6_parts::{parts, Entry};
use crate::node6_projection::{held, LIFECYCLE_CAPABILITY};

/// A declaration that this build reads but cannot check (AD-3405, projection table). A verdict must not rest on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hold {
    /// The slice that adds the check, for example `S8 signature conformity`.
    pub capability: &'static str,
    /// The component that declares the item.
    pub component: String,
    /// The declared item: `interface.operation` or the type name.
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
                first_repeat(fields.0.iter().map(|f| f.name.as_str())),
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

    /// A field that the projection drops is held; the table in `node6_projection` says which.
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

    fn operation(&mut self, op: &Operation, item: &str, parent_planned: bool) {
        self.field("Operation.async", op.is_async.is_some(), item);
        self.field("Operation.signature", op.signature.is_some(), item);
        self.field("Operation.errors", op.errors.is_some(), item);
        self.planned(
            "Operation.lifecycle",
            parent_planned || op.lifecycle.is_some(),
            item,
        );
    }
}

fn holds_of(parts: &Parts<'_>, has_consumer: bool) -> Vec<Hold> {
    let mut holds = Holds {
        component: parts.id,
        list: Vec::new(),
    };
    let planned = parts.lifecycle.is_some();
    for interface in parts.provides {
        for op in &interface.operations.0 {
            holds.operation(
                op,
                &format!("{}.{}", interface.id.as_str(), op.name.as_str()),
                planned,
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
            matches!(data, DataType::Record { .. }),
            name,
        );
        holds.field(
            "DataType.values",
            matches!(data, DataType::Enumeration { .. }),
            name,
        );
        for method in data.methods() {
            let item = format!("{name}.{}", method.name.as_str());
            holds.field("DataType.methods", true, &item);
            holds.operation(method, &item, planned || data.is_planned());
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
            grant.uses.is_some(),
            &format!("uses of {}", grant.component.as_str()),
        );
        holds.field(
            "Grant.lifecycle",
            planned || grant.lifecycle.is_some(),
            &item,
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

/// SM2 and SM3 for the grants of one component.
fn grants(parts: &Parts<'_>, provided: &BTreeMap<&str, BTreeSet<String>>) -> Result<(), String> {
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
        let Some(operations) = provided.get(provider) else {
            return Err(format!(
                "SM2 component {:?} requires {provider:?}, which no node declares",
                parts.id
            ));
        };
        if let Some(missing) = grant
            .through
            .0
            .iter()
            .find(|entry| !operations.contains(entry.as_str()))
        {
            return Err(format!(
                "SM3 through {:?} names no operation that {provider:?} declares",
                missing.as_str()
            ));
        }
    }
    Ok(())
}

/// The `interface.operation` names that a component declares.
fn operation_keys(parts: &Parts<'_>) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    for interface in parts.provides {
        for operation in &interface.operations.0 {
            keys.insert(format!(
                "{}.{}",
                interface.id.as_str(),
                operation.name.as_str()
            ));
        }
    }
    keys
}

/// SM20 and SM21: one node per directory, with disjoint explicit ownership.
fn ownership(entries: &[Entry<'_>]) -> Result<(), Finding> {
    let mut seen = BTreeMap::new();
    let mut explicit = BTreeMap::new();
    let mut implicit = Vec::new();
    for entry in entries {
        let directory = entry
            .file
            .rsplit_once('/')
            .map_or("", |(directory, _)| directory);
        if let Some(first) = seen.insert(directory, entry.file) {
            return Err(Finding {
                file: entry.file.to_owned(),
                message: format!(
                    "SM20 {first:?} and {:?} share the directory {directory:?}",
                    entry.file
                ),
            });
        }
        let Some(paths) = parts(entry.node).owns else {
            implicit.push((directory, entry.file));
            continue;
        };
        for path in paths {
            let path = path.as_str();
            if let Some(first) = explicit.insert(path, entry.file) {
                return Err(overlap(entry.file, path, first, path));
            }
        }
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
        let Node6::Child(child) = entry.node else {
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

/// Check the semantic rules SM1 to SM3, SM6, SM8, SM15, SM17, SM20 and SM21 on the whole tree.
pub(crate) fn check(entries: &[Entry<'_>]) -> Result<(), Finding> {
    ownership(entries)?;
    child_scan_scope(entries)?;
    let all: Vec<(&str, Parts<'_>)> = entries
        .iter()
        .map(|entry| (entry.file, parts(entry.node)))
        .collect();
    let provided: BTreeMap<&str, BTreeSet<String>> =
        all.iter().map(|(_, p)| (p.id, operation_keys(p))).collect();
    let declared = crate::node6_references::declared(&all);
    for (file, p) in &all {
        unique_names(p)
            .and_then(|()| planned_ports(p))
            .and_then(|()| grants(p, &provided))
            .and_then(|()| crate::node6_references::check(p, &declared))
            .map_err(|message| Finding {
                file: (*file).to_owned(),
                message,
            })?;
    }
    Ok(())
}
