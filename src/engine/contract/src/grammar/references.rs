// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The reference rules of a marker-6 tree: SM6 (a type name is a builtin or a declared type), SM8 (a type of another
//! component needs a grant to it) and SM15 (a `uses` entry names a declared type and members that it declares).
//! They read the contract only, so each is decided at load: an unresolved reference is a named finding, never a
//! pass. No collector states the signature of the code, so the signature is not compared with the code.

use std::collections::{BTreeMap, BTreeSet};

use crate::grammar::names::is_builtin;
use crate::grammar::node::{DataType, EnumValue, Operation, TypeExpr, Use};
use crate::grammar::parts::Parts;

pub(crate) struct DeclaredType<'a> {
    data: &'a DataType,
    members: BTreeMap<&'a str, usize>,
}

type Types<'a> = BTreeMap<&'a str, DeclaredType<'a>>;

/// The declared types of each component, indexed by name.
pub(crate) type Declared<'a> = BTreeMap<&'a str, Types<'a>>;

pub(crate) fn declared<'a>(all: &[(&'a str, Parts<'a>)]) -> Declared<'a> {
    all.iter()
        .map(|(_, parts)| {
            let types = parts
                .types
                .iter()
                .map(|data| {
                    (
                        data.name(),
                        DeclaredType {
                            data,
                            members: members(data),
                        },
                    )
                })
                .collect();
            (parts.id, types)
        })
        .collect()
}

/// The methods, the fields, the variants and the plain values of a type.
fn members(data: &DataType) -> BTreeMap<&str, usize> {
    let own = data.methods().iter().map(|method| method.name.as_str());
    let more: Vec<&str> = match data {
        DataType::Record { fields, .. } => fields
            .iter()
            .flat_map(|list| &list.0)
            .map(|f| f.name.as_str())
            .collect(),
        DataType::Enumeration { values, .. } => values
            .0
            .iter()
            .map(|value| match value {
                EnumValue::Plain(name) => name.as_str(),
                EnumValue::Carrying(variant) => variant.name.as_str(),
            })
            .collect(),
        DataType::External { .. } | DataType::Alias { .. } | DataType::Opaque { .. } => Vec::new(),
    };
    let mut counts = BTreeMap::new();
    for member in own.chain(more) {
        *counts.entry(member).or_default() += 1;
    }
    counts
}

pub(crate) fn names<'a>(expr: &'a TypeExpr, out: &mut Vec<&'a str>) {
    match expr {
        TypeExpr::Name(name) => out.push(name.as_str()),
        TypeExpr::Optional(inner) => names(&inner.optional, out),
        TypeExpr::List(inner) => names(&inner.list, out),
        TypeExpr::Set(inner) => names(&inner.set, out),
        TypeExpr::Map(pair) => [&pair.map.0, &pair.map.1]
            .into_iter()
            .for_each(|inner| names(inner, out)),
        TypeExpr::Result(pair) => [&pair.result.0, &pair.result.1]
            .into_iter()
            .for_each(|inner| names(inner, out)),
        TypeExpr::Tuple(tuple) => tuple.tuple.0.iter().for_each(|inner| names(inner, out)),
    }
}

/// The type names that an operation writes, each with the place that writes it.
fn operation_names<'a>(operation: &'a Operation, place: &str, out: &mut Vec<(String, &'a str)>) {
    let mut found = Vec::new();
    if let Some(signature) = &operation.signature {
        for parameter in &signature.parameters {
            names(&parameter.ty, &mut found);
        }
        names(&signature.returns, &mut found);
    }
    for error in operation.errors.iter().flat_map(|list| &list.0) {
        names(error, &mut found);
    }
    out.extend(
        found
            .into_iter()
            .map(|name| (format!("{place}.{}", operation.name.as_str()), name)),
    );
}

/// Validation and transport must follow the same record and variant references.
pub(crate) fn data_names(data: &DataType) -> Vec<&str> {
    let mut found = Vec::new();
    match data {
        DataType::Record {
            fields, projection, ..
        } => {
            for field in fields.iter().flat_map(|list| &list.0) {
                names(&field.ty, &mut found);
            }
            if let Some(list) = projection {
                found.extend(list.0.iter().map(|name| name.as_str()));
            }
        }
        DataType::Enumeration { values, .. } => {
            for value in &values.0 {
                let EnumValue::Carrying(variant) = value else {
                    continue;
                };
                for field in &variant.fields.0 {
                    names(&field.ty, &mut found);
                }
            }
        }
        DataType::External { .. } | DataType::Alias { .. } | DataType::Opaque { .. } => {}
    }
    found
}

/// Every type name that a component writes, each with its place.
fn written<'a>(parts: &Parts<'a>) -> Vec<(String, &'a str)> {
    let mut out = Vec::new();
    for interface in parts.provides {
        for operation in &interface.operations.0 {
            operation_names(operation, interface.id.as_str(), &mut out);
        }
    }
    for data in parts.types {
        let place = data.name();
        for method in data.methods() {
            operation_names(method, place, &mut out);
        }
        out.extend(
            data_names(data)
                .into_iter()
                .map(|name| (place.to_owned(), name)),
        );
    }
    for constant in parts.constants {
        let mut found = Vec::new();
        names(&constant.ty, &mut found);
        out.extend(
            found
                .into_iter()
                .map(|name| (constant.name.as_str().to_owned(), name)),
        );
    }
    out
}

/// SM6 and SM8 for the type names of one component.
fn type_names(parts: &Parts<'_>, declared: &Declared<'_>) -> Result<(), String> {
    for (place, name) in written(parts) {
        if is_builtin(name) {
            continue;
        }
        let (provider, item) = name.split_once('.').unwrap_or((parts.id, name));
        let known = declared
            .get(provider)
            .is_some_and(|types| types.contains_key(item));
        if !known {
            return Err(format!(
                "SM6 type {name:?} at {place:?} of component {:?} is no builtin and no declared type",
                parts.id
            ));
        }
        if provider != parts.id
            && !parts
                .requires
                .iter()
                .any(|grant| grant.component.as_str() == provider)
        {
            return Err(format!(
                "SM8 type {name:?} at {place:?} of component {:?} needs a grant to {provider:?}",
                parts.id
            ));
        }
    }
    Ok(())
}

/// SM15 for member references. A provider interface must publish only active, bound local types.
fn check_uses(
    uses: &[Use],
    types: &Types<'_>,
    at: &str,
    interface_operations: Option<&BTreeSet<&str>>,
) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for used in uses {
        let name = used.ty.as_str();
        let Some(declared) = types.get(name) else {
            return Err(format!("SM15 {at} names undeclared type {name:?}"));
        };
        if !seen.insert(name) {
            return Err(format!("SM15 {at} names the type {name:?} twice"));
        }
        if used.projection == Some(false) || (used.members.is_none() && used.projection.is_none()) {
            return Err(format!(
                "SM15 {at}: {name:?} needs members or projection: true"
            ));
        }
        if used.projection.is_some()
            && !matches!(
                declared.data,
                DataType::Record {
                    projection: Some(_),
                    ..
                }
            )
        {
            return Err(format!("SM15 {at}: {name:?} publishes no projection"));
        }
        if let Some(operations) = interface_operations {
            let binding = interface_type_binding(types, declared.data, at)?;
            if overlaps_operation(
                operations,
                declared.data,
                binding,
                used.members().iter().map(|member| member.as_str()),
            ) {
                return Err(format!("SM15 {at} overlaps an operation for type {name:?}"));
            }
        }
        for member in used.members() {
            let member = member.as_str();
            let Some(count) = declared.members.get(member) else {
                return Err(format!("SM15 {at}: {name:?} declares no member {member:?}"));
            };
            if (interface_operations.is_some() || used.projection.is_some())
                && (*count > 1 || planned_member(declared.data, member))
            {
                return Err(format!(
                    "SM15 {at}: {name:?} member {member:?} is planned or ambiguous"
                ));
            }
        }
    }
    Ok(())
}

fn interface_type_binding<'a>(
    types: &Types<'_>,
    data: &'a DataType,
    at: &str,
) -> Result<&'a str, String> {
    let name = data.name();
    let Some(binding) = data.binding().filter(|_| !data.is_planned()) else {
        return Err(format!(
            "SM15 {at} names {name:?}, which has no active local binding"
        ));
    };
    if types.values().map(|ty| ty.data).any(|other| {
        other.name() != name && !other.is_planned() && other.binding() == Some(binding)
    }) {
        return Err(format!(
            "SM15 {at} names {name:?}, which has an ambiguous binding"
        ));
    }
    Ok(binding.as_str())
}

/// Whether this member is planned.
pub(crate) fn planned_member(data: &DataType, name: &str) -> bool {
    data.methods()
        .iter()
        .any(|method| method.name.as_str() == name && method.lifecycle.is_some())
}

/// Whether one selected operation repeats transport or member access.
pub(crate) fn overlaps_operation<'a>(
    operations: &BTreeSet<&str>,
    data: &DataType,
    binding: &str,
    members: impl IntoIterator<Item = &'a str>,
) -> bool {
    let owner = binding.replacen(':', ".", 1);
    operations.contains(binding)
        || members.into_iter().any(|member| {
            operations.contains(format!("{owner}:{member}").as_str())
                || data.methods().iter().any(|method| {
                    method.name.as_str() == member
                        && method
                            .binding
                            .as_ref()
                            .is_some_and(|binding| operations.contains(binding.as_str()))
                })
        })
}

fn transport(types: &Types<'_>, name: &str, at: &str) -> Result<(), String> {
    let declared = types
        .get(name)
        .ok_or_else(|| format!("SM15 {at} names undeclared type {name:?}"))?;
    if matches!(declared.data, DataType::Alias { .. }) {
        return Err(format!("SM15 {at}: alias {name:?} requires explicit uses"));
    }
    interface_type_binding(types, declared.data, at)?;
    Ok(())
}

/// SM15 for `uses` entries on grants and provider interfaces.
fn uses(parts: &Parts<'_>, declared: &Declared<'_>) -> Result<(), String> {
    for grant in parts.requires {
        if grant.uses.is_none() && grant.types.is_none() {
            continue;
        }
        let provider = grant.component.as_str();
        let at = format!("uses of {provider:?} in component {:?}", parts.id);
        let types = declared
            .get(provider)
            .ok_or_else(|| format!("SM15 {at} has no provider"))?;
        if let Some(uses) = &grant.uses {
            check_uses(&uses.0, types, &at, None)?;
        }
        for name in grant.types.iter().flat_map(|list| &list.0) {
            transport(types, name.as_str(), &at)?;
        }
    }
    let types = declared
        .get(parts.id)
        .ok_or_else(|| format!("SM15 no types indexed for {:?}", parts.id))?;
    for data in parts.types {
        let DataType::Record {
            fields,
            projection,
            open_fields,
            ..
        } = data
        else {
            continue;
        };
        if fields.is_some() == projection.is_some() {
            return Err(format!(
                "SM15 record {:?} requires either fields or projection",
                data.name()
            ));
        }
        if *open_fields == Some(false) {
            return Err(format!(
                "SM15 record {:?}: open_fields must be true when stated",
                data.name()
            ));
        }
        if open_fields.is_some() && (projection.is_some() || fields.is_none()) {
            return Err(format!(
                "SM15 record {:?}: open_fields requires fields and forbids projection",
                data.name()
            ));
        }
        if let Some(list) = projection {
            let at = format!("projection of {:?} in {:?}", data.name(), parts.id);
            if parts.lifecycle.is_some() {
                return Err(format!("SM15 {at} requires an active provider"));
            }
            interface_type_binding(types, data, &at)?;
            for name in &list.0 {
                transport(types, name.as_str(), &at)?;
            }
        }
    }
    for interface in parts.provides {
        let uses = interface.uses.as_ref().map_or(&[][..], |list| &list.0);
        let at = format!(
            "uses of interface {:?} in component {:?}",
            interface.id.as_str(),
            parts.id
        );
        if interface.operations.0.is_empty()
            && !uses
                .iter()
                .any(|used| used.projection == Some(true) || !used.members().is_empty())
        {
            return Err(format!(
                "SM15 {at} must name at least one member when operations is empty"
            ));
        }
        if uses.is_empty() {
            continue;
        }
        if parts.lifecycle.is_some() {
            return Err(format!(
                "SM15 {at} cannot publish members on a planned component"
            ));
        }
        let operations = interface
            .operations
            .0
            .iter()
            .filter(|op| op.lifecycle.is_none())
            .filter_map(|op| op.binding.as_ref().map(|binding| binding.as_str()))
            .collect();
        check_uses(uses, types, &at, Some(&operations))?;
    }
    Ok(())
}

/// SM6, SM8 and SM15 for one component.
pub(crate) fn check(parts: &Parts<'_>, declared: &Declared<'_>) -> Result<(), String> {
    type_names(parts, declared).and_then(|()| uses(parts, declared))
}
