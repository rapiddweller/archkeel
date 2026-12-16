// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The reference rules of a marker-6 tree: SM6 (a type name is a builtin or a declared type), SM8 (a type of another
//! component needs a grant to it) and SM15 (a `uses` entry names a declared type and members that it declares).
//! They read the contract only, so each is decided at load: an unresolved reference is a named finding, never a
//! pass. No collector states the signature of the code, so the signature is not compared with the code.

use std::collections::{BTreeMap, BTreeSet};

use crate::node6::{DataType, EnumValue, Operation, TypeExpr};
use crate::node6_names::is_builtin;
use crate::node6_parts::Parts;

/// The member names of each declared type, for each component.
pub(crate) type Declared<'a> = BTreeMap<&'a str, BTreeMap<&'a str, BTreeSet<&'a str>>>;

pub(crate) fn declared<'a>(all: &[(&'a str, Parts<'a>)]) -> Declared<'a> {
    all.iter()
        .map(|(_, parts)| {
            let types = parts
                .types
                .iter()
                .map(|data| (data.name(), members(data)))
                .collect();
            (parts.id, types)
        })
        .collect()
}

/// The methods, the fields, the variants and the plain values of a type.
fn members(data: &DataType) -> BTreeSet<&str> {
    let own = data.methods().iter().map(|method| method.name.as_str());
    let more: Vec<&str> = match data {
        DataType::Record { fields, .. } => fields.0.iter().map(|f| f.name.as_str()).collect(),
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
    own.chain(more).collect()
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
        let mut found = Vec::new();
        for method in data.methods() {
            operation_names(method, place, &mut out);
        }
        match data {
            DataType::Record { fields, .. } => {
                fields
                    .0
                    .iter()
                    .for_each(|field| names(&field.ty, &mut found));
            }
            DataType::Enumeration { values, .. } => {
                let carried = values.0.iter().filter_map(|value| match value {
                    EnumValue::Carrying(variant) => Some(variant),
                    _ => None,
                });
                for variant in carried {
                    variant
                        .fields
                        .0
                        .iter()
                        .for_each(|f| names(&f.ty, &mut found));
                }
            }
            DataType::External { .. } | DataType::Alias { .. } | DataType::Opaque { .. } => {}
        }
        out.extend(found.into_iter().map(|name| (place.to_owned(), name)));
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

/// SM15 for the `uses` entries of the grants of one component.
fn uses(parts: &Parts<'_>, declared: &Declared<'_>) -> Result<(), String> {
    for grant in parts.requires {
        let provider = grant.component.as_str();
        let mut seen = BTreeSet::new();
        for used in grant.uses.iter().flat_map(|list| &list.0) {
            let name = used.ty.as_str();
            let Some(members) = declared.get(provider).and_then(|types| types.get(name)) else {
                return Err(format!(
                    "SM15 uses of {provider:?} in component {:?} names the type {name:?}, which it does not declare",
                    parts.id
                ));
            };
            if !seen.insert(name) {
                return Err(format!(
                    "SM15 uses of {provider:?} in component {:?} names the type {name:?} twice",
                    parts.id
                ));
            }
            if let Some(member) = used
                .members
                .0
                .iter()
                .find(|m| !members.contains(m.as_str()))
            {
                return Err(format!(
                    "SM15 uses of {provider:?} in component {:?}: {name:?} declares no member {:?}",
                    parts.id,
                    member.as_str()
                ));
            }
        }
    }
    Ok(())
}

/// SM6, SM8 and SM15 for one component.
pub(crate) fn check(parts: &Parts<'_>, declared: &Declared<'_>) -> Result<(), String> {
    type_names(parts, declared).and_then(|()| uses(parts, declared))
}
