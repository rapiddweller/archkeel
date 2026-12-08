// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The semantic checks of a marker-6 tree that need more than one file (frozen grammar, SM1 to SM3):
//! names are unique where the grammar says so; a grant names a declared component, once; `through`
//! resolves to an operation that the provider declares. These checks read the contract only. They
//! give no verdict: only Eval decides.

use std::collections::{BTreeMap, BTreeSet};

use crate::node6::{
    Constant, DataType, DecidedBy, EnumValue, Grant, Interface, Lifecycle, Operation, Signature,
};
use crate::node6_names::{ModulePath, Text};
use crate::node6_parse::Node6;
use crate::node6_projection::{held, LIFECYCLE_CAPABILITY};

/// One node of the tree and the file that holds it.
pub(crate) struct Entry<'a> {
    /// The repository-relative file of the node.
    pub(crate) file: &'a str,
    /// The parsed node.
    pub(crate) node: &'a Node6,
}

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

/// The parts of a node that every node holds, root or not.
pub(crate) struct Parts<'a> {
    pub(crate) id: &'a str,
    pub(crate) responsibilities: Vec<&'a str>,
    pub(crate) forbidden: Vec<&'a str>,
    pub(crate) layer: Option<&'a str>,
    pub(crate) lifecycle: Option<&'a Lifecycle>,
    pub(crate) decided_by: Option<&'a DecidedBy>,
    pub(crate) modules: &'a [ModulePath],
    pub(crate) provides: &'a [Interface],
    pub(crate) types: &'a [DataType],
    pub(crate) constants: &'a [Constant],
    pub(crate) requires: &'a [Grant],
}

/// The common parts of a node.
pub(crate) fn parts(node: &Node6) -> Parts<'_> {
    macro_rules! of {
        ($n:expr) => {
            Parts {
                id: $n.id.as_str(),
                responsibilities: $n.responsibilities.0.iter().map(Text::as_str).collect(),
                forbidden: $n
                    .forbidden_responsibilities
                    .as_ref()
                    .map_or_else(Vec::new, |l| l.0.iter().map(Text::as_str).collect()),
                layer: $n.layer.as_ref().map(Text::as_str),
                lifecycle: $n.lifecycle.as_ref(),
                decided_by: $n.decided_by.as_ref(),
                modules: $n.modules.as_ref().map_or(&[], |m| m.0.as_slice()),
                provides: $n.provides.as_deref().unwrap_or_default(),
                types: $n.types.as_deref().unwrap_or_default(),
                constants: $n.constants.as_deref().unwrap_or_default(),
                requires: $n.requires.as_deref().unwrap_or_default(),
            }
        };
    }
    match node {
        Node6::Root(n) => of!(n),
        Node6::Child(n) => of!(n),
    }
}

impl DataType {
    /// The name of the type.
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Record { name, .. }
            | Self::Enumeration { name, .. }
            | Self::Opaque { name, .. } => name.as_str(),
        }
    }

    fn is_planned(&self) -> bool {
        match self {
            Self::Record { lifecycle, .. }
            | Self::Enumeration { lifecycle, .. }
            | Self::Opaque { lifecycle, .. } => lifecycle.is_some(),
        }
    }

    fn is_bound(&self) -> bool {
        match self {
            Self::Record { binding, .. }
            | Self::Enumeration { binding, .. }
            | Self::Opaque { binding, .. } => binding.is_some(),
        }
    }

    /// The methods of the type: the operation model again.
    pub(crate) fn methods(&self) -> &[Operation] {
        match self {
            Self::Record { methods, .. }
            | Self::Enumeration { methods, .. }
            | Self::Opaque { methods, .. } => {
                methods.as_ref().map_or(&[], |list| list.0.as_slice())
            }
        }
    }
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

/// SM1: names that must be unique inside one component.
fn unique_names(parts: &Parts<'_>) -> Result<(), String> {
    let repeat = |what: &str, name: Option<&str>| match name {
        Some(name) => Err(format!(
            "SM1 {what} {name:?} repeats in component {:?}",
            parts.id
        )),
        None => Ok(()),
    };
    repeat(
        "interface",
        first_repeat(parts.provides.iter().map(|i| i.id.as_str())),
    )?;
    repeat("type", first_repeat(parts.types.iter().map(DataType::name)))?;
    repeat(
        "constant",
        first_repeat(parts.constants.iter().map(|c| c.name.as_str())),
    )?;
    for interface in parts.provides {
        repeat(
            "operation",
            first_repeat(interface.operations.0.iter().map(|o| o.name.as_str())),
        )?;
        for operation in &interface.operations.0 {
            repeat("parameter", signature_names(operation.signature.as_ref()))?;
        }
    }
    for data in parts.types {
        repeat(
            "method",
            first_repeat(data.methods().iter().map(|m| m.name.as_str())),
        )?;
        for method in data.methods() {
            repeat("parameter", signature_names(method.signature.as_ref()))?;
        }
        match data {
            DataType::Record { fields, .. } => repeat(
                "field",
                first_repeat(fields.0.iter().map(|f| f.name.as_str())),
            )?,
            DataType::Enumeration { values, .. } => enumeration_names(&values.0, &repeat)?,
            DataType::Opaque { .. } => {}
        }
    }
    Ok(())
}

/// SM1 for the values of an enumeration and the fields of the values that carry fields.
fn enumeration_names(
    values: &[EnumValue],
    repeat: &impl Fn(&str, Option<&str>) -> Result<(), String>,
) -> Result<(), String> {
    let names = values.iter().map(|value| match value {
        EnumValue::Plain(name) => name.as_str(),
        EnumValue::Carrying(variant) => variant.name.as_str(),
    });
    repeat("value", first_repeat(names))?;
    for variant in values.iter().filter_map(|value| match value {
        EnumValue::Carrying(variant) => Some(variant),
        EnumValue::Plain(_) => None,
    }) {
        repeat(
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

    /// A planned item with no binding cannot be listed as planned for Eval.
    fn planned(&mut self, name: &'static str, planned: bool, bound: bool, item: &str) {
        if planned && !bound {
            self.push(LIFECYCLE_CAPABILITY, name, item);
        }
    }

    fn operation(&mut self, op: &Operation, item: &str) {
        self.field("Operation.async", op.is_async.is_some(), item);
        self.field("Operation.signature", op.signature.is_some(), item);
        self.field("Operation.errors", op.errors.is_some(), item);
        self.planned(
            "Operation.lifecycle",
            op.lifecycle.is_some(),
            op.binding.is_some(),
            item,
        );
    }
}

fn holds_of(parts: &Parts<'_>) -> Vec<Hold> {
    let mut holds = Holds {
        component: parts.id,
        list: Vec::new(),
    };
    for interface in parts.provides {
        for op in &interface.operations.0 {
            holds.operation(
                op,
                &format!("{}.{}", interface.id.as_str(), op.name.as_str()),
            );
        }
    }
    for data in parts.types {
        let name = data.name();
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
            holds.field("DataType.methods", true, name);
            holds.operation(method, &format!("{name}.{}", method.name.as_str()));
        }
        holds.planned(
            "DataType.lifecycle",
            data.is_planned(),
            data.is_bound(),
            name,
        );
    }
    for constant in parts.constants {
        let name = constant.name.as_str();
        holds.field("Constant.type", true, name);
        holds.planned(
            "Constant.lifecycle",
            constant.lifecycle.is_some(),
            constant.binding.is_some(),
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
        holds.field("Grant.lifecycle", grant.lifecycle.is_some(), &item);
    }
    holds.list
}

/// The holds of every node of the tree.
pub(crate) fn holds(entries: &[Entry<'_>]) -> Vec<Hold> {
    entries
        .iter()
        .flat_map(|entry| holds_of(&parts(entry.node)))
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

/// SM20: one component for each directory. A directory is the boundary of its component; two nodes
/// cannot share it, and the model never resolves such a tie.
fn one_per_directory(entries: &[Entry<'_>]) -> Result<(), Finding> {
    let mut seen = BTreeMap::new();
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
    }
    Ok(())
}

/// Check the semantic rules SM1 to SM3, SM6, SM8, SM15 and SM20 on the whole tree. The first finding wins.
pub(crate) fn check(entries: &[Entry<'_>]) -> Result<(), Finding> {
    one_per_directory(entries)?;
    let all: Vec<(&str, Parts<'_>)> = entries
        .iter()
        .map(|entry| (entry.file, parts(entry.node)))
        .collect();
    let provided: BTreeMap<&str, BTreeSet<String>> =
        all.iter().map(|(_, p)| (p.id, operation_keys(p))).collect();
    let declared = crate::node6_references::declared(&all);
    for (file, p) in &all {
        unique_names(p)
            .and_then(|()| grants(p, &provided))
            .and_then(|()| crate::node6_references::check(p, &declared))
            .map_err(|message| Finding {
                file: (*file).to_owned(),
                message,
            })?;
    }
    Ok(())
}
