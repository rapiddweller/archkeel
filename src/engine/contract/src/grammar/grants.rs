// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Provider surfaces and narrowed grant projection for marker-6 contract trees (AD-3405).
//!
//! A grant with selected operations receives only the provider type bindings referenced (directly
//! or transitively) by those operations' signatures and errors, plus the provider types named in
//! `types` and direct and inherited `uses`. `grant.constants` grants only written constant bindings. Their types do not add
//! any grants. An omitted permission never blanket-grants provider types.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::{invalid, ParseError};
use crate::grammar::declarations::MemberUse;
use crate::grammar::node::{self, DataType, EnumValue, Grant, Interface, Operation, Use};
use crate::grammar::parse::Node6;
use crate::grammar::parts::{parts, Parts};
use crate::grammar::references::{names as type_expr_names, overlaps_operation, planned_member};
use crate::macros::{wrap_all, Wrap};
use crate::model::{ComponentLabel, DecidedBy, Requirement};

/// One declared operation on a provider's surface.
struct OperationSurface {
    position: usize,
    planned: bool,
    binding: Option<String>,
    /// Raw type names written in `signature` (`parameters`, `returns`) and `errors`.
    referenced_types: Vec<String>,
}

/// One declared `DataType` on a provider's surface.
struct TypeSurface<'a> {
    data: &'a DataType,
    /// Raw type names written in `fields`, carrying `variants`, and `methods`.
    referenced_types: Vec<String>,
}

/// What a provider offers, as the bindings and type references that the projection reads.
#[derive(Default)]
pub(crate) struct Surface<'a> {
    /// Provider component id, for resolving qualified `provider_id.Type` references.
    id: &'a str,
    planned_component: bool,
    /// Declared interface names, including member-only interfaces.
    interfaces: BTreeMap<&'a str, &'a [Use]>,
    /// `interface.operation` to its explicit binding and referenced type names.
    operations: BTreeMap<String, OperationSurface>,
    /// Declared `DataType` name to its binding, lifecycle, and referenced type names, in order.
    types: Vec<TypeSurface<'a>>,
    /// The names and exact bindings of active constants, in declaration order.
    constants: Vec<(String, String)>,
    /// Whole-module ports (for `Component.public` only; never auto-granted as `type_bindings`).
    modules: Vec<String>,
    /// The bindings of the planned items.
    pub(crate) planned: Vec<String>,
}

fn operation_type_names(operation: &Operation) -> Vec<String> {
    let mut found = Vec::new();
    if let Some(signature) = &operation.signature {
        for parameter in &signature.parameters {
            type_expr_names(&parameter.ty, &mut found);
        }
        type_expr_names(&signature.returns, &mut found);
    }
    for error in operation.errors.iter().flat_map(|list| &list.0) {
        type_expr_names(error, &mut found);
    }
    found.into_iter().map(str::to_owned).collect()
}

fn data_type_references(data: &DataType) -> Vec<String> {
    let mut found = Vec::new();
    match data {
        DataType::Record { fields, .. } => {
            for field in &fields.0 {
                type_expr_names(&field.ty, &mut found);
            }
        }
        DataType::Enumeration { values, .. } => {
            let fields = values
                .0
                .iter()
                .filter_map(|value| match value {
                    EnumValue::Carrying(variant) => Some(&variant.fields.0),
                    EnumValue::Plain(_) => None,
                })
                .flatten();
            for field in fields {
                type_expr_names(&field.ty, &mut found);
            }
        }
        DataType::External { .. } | DataType::Alias { .. } | DataType::Opaque { .. } => {}
    }
    let mut out: Vec<String> = found.into_iter().map(str::to_owned).collect();
    for method in data.methods().iter().filter(|m| m.lifecycle.is_none()) {
        out.extend(operation_type_names(method));
    }
    out
}

fn operations<'a>(interfaces: &'a [Interface], surface: &mut Surface<'a>) {
    for interface in interfaces {
        let id = interface.id.as_str();
        let uses = interface.uses.as_ref().map_or(&[][..], |list| &list.0);
        surface.interfaces.insert(id, uses);
        for (position, operation) in interface.operations.0.iter().enumerate() {
            let key = format!("{id}.{}", operation.name.as_str());
            let binding = operation.binding.as_ref().map(|b| b.as_str().to_owned());
            if operation.lifecycle.is_some() {
                surface.planned.extend(binding.clone());
            }
            surface.operations.insert(
                key,
                OperationSurface {
                    position,
                    planned: operation.lifecycle.is_some(),
                    binding,
                    referenced_types: operation_type_names(operation),
                },
            );
        }
    }
}

/// The surface of one node.
pub(crate) fn surface<'a>(parts: &Parts<'a>) -> Surface<'a> {
    let mut surface = Surface {
        id: parts.id,
        planned_component: parts.lifecycle.is_some(),
        ..Surface::default()
    };
    operations(parts.provides, &mut surface);
    for data in parts.types {
        if data.is_planned() {
            surface
                .planned
                .extend(data.binding().map(|b| b.as_str().to_owned()));
        }
        for method in data.methods().iter().filter(|m| m.lifecycle.is_some()) {
            if let Some(binding) = &method.binding {
                surface.planned.push(binding.as_str().to_owned());
            }
        }
        surface.types.push(TypeSurface {
            data,
            referenced_types: data_type_references(data),
        });
    }
    for constant in parts.constants {
        if let Some(binding) = constant.binding.as_ref().map(|b| b.as_str().to_owned()) {
            if constant.lifecycle.is_some() {
                surface.planned.push(binding);
            } else {
                surface
                    .constants
                    .push((constant.name.as_str().to_owned(), binding));
            }
        }
    }
    surface
        .modules
        .extend(parts.modules.iter().map(|m| m.as_str().to_owned()));
    surface
}

/// All active public bindings and module ports owned by a node (`Component.public`).
pub(crate) fn present(surface: &Surface<'_>) -> Vec<String> {
    let mut all: Vec<String> = surface
        .operations
        .values()
        .filter(|op| !op.planned)
        .filter_map(|op| op.binding.clone())
        .collect();
    all.extend(
        surface
            .types
            .iter()
            .filter(|ty| !ty.data.is_planned())
            .filter_map(|ty| ty.data.binding().map(|b| b.as_str().to_owned())),
    );
    all.extend(surface.constants.iter().map(|(_, binding)| binding.clone()));
    all.extend(surface.modules.iter().cloned());
    all
}

/// Resolve an unqualified `Name` or qualified `provider_id.Name` to a declared provider `DataType`.
fn resolve_provider_type<'a>(provider: &Surface<'a>, raw: &str) -> Option<&'a str> {
    let local = match raw.split_once('.') {
        Some((component, name)) if component == provider.id => name,
        Some(_) => return None,
        None => raw,
    };
    provider
        .types
        .iter()
        .find(|ty| ty.data.name() == local && !ty.data.is_planned())
        .map(|ty| ty.data.name())
}

/// Active explicit bindings for `seeds` and all provider types transitively referenced by them.
fn transitive_type_bindings(
    provider: &Surface<'_>,
    seeds: impl IntoIterator<Item = String>,
    uses: &[MemberUse],
) -> Vec<String> {
    let mut visited = BTreeSet::new();
    let mut queue = Vec::new();
    for seed in seeds {
        if let Some(name) = resolve_provider_type(provider, &seed) {
            if visited.insert(name.to_owned()) {
                queue.push(name.to_owned());
            }
        }
    }
    while let Some(current) = queue.pop() {
        let Some(ty) = provider.types.iter().find(|ty| ty.data.name() == current) else {
            continue;
        };
        let neighbors = ty
            .referenced_types
            .iter()
            .filter_map(|raw| resolve_provider_type(provider, raw));
        for next in neighbors {
            if visited.insert(next.to_owned()) {
                queue.push(next.to_owned());
            }
        }
    }
    // Retain provider order even when the signature reaches a type more than once.
    let mut bindings = Vec::new();
    let mut seen = BTreeSet::new();
    let active = provider
        .types
        .iter()
        .filter(|ty| {
            let name = ty.data.name();
            !ty.data.is_planned()
                && visited.contains(name)
                && (!matches!(ty.data, DataType::Alias { .. })
                    || uses.iter().any(|entry| entry.type_name == name))
        })
        .filter_map(|ty| ty.data.binding().map(|b| b.as_str()));
    for binding in active {
        if seen.insert(binding) {
            bindings.push(binding.to_owned());
        }
    }
    bindings
}

/// Separated selectors and typed metadata of one grant.
struct ProjectedGrant {
    through: Vec<String>,
    constant_bindings: Vec<String>,
    granted_operations: Vec<String>,
    type_bindings: Vec<String>,
    uses: Vec<MemberUse>,
    required: bool,
}

#[derive(Default)]
struct Selected<'a> {
    operations: Vec<(&'a str, &'a OperationSurface)>,
    uses: Vec<&'a Use>,
}

/// Resolve SM3 selectors in grant order, with whole interfaces in provider declaration order.
fn select<'a>(grant: &Grant, provider: &'a Surface<'_>) -> Result<Selected<'a>, ParseError> {
    let mut seen = BTreeSet::new();
    let mut selected = Selected::default();
    for entry in &grant.through.0 {
        let name = entry.as_str();
        let unknown = || {
            invalid(format!(
                "SM3 through {name:?} names no interface or operation that {:?} declares",
                provider.id
            ))
        };
        let explicit = name.contains('.');
        let operations = if explicit {
            vec![provider
                .operations
                .get_key_value(name)
                .ok_or_else(unknown)?]
        } else {
            let uses = *provider.interfaces.get(name).ok_or_else(unknown)?;
            selected.uses.extend(uses);
            let prefix = format!("{name}.");
            let mut members: Vec<_> = provider
                .operations
                .range(prefix.clone()..)
                .take_while(|(key, _)| key.starts_with(&prefix))
                .collect();
            members.sort_unstable_by_key(|(_, op)| op.position);
            if uses.is_empty()
                && !members
                    .iter()
                    .any(|(_, op)| !op.planned && op.binding.is_some())
            {
                return Err(invalid(format!(
                    "SM3 interface {name:?} has no active bound operation or member grant"
                )));
            }
            members
        };
        for (key, op) in operations {
            if !seen.insert(key.as_str()) {
                return Err(invalid(format!(
                    "SM3 through {name:?} overlaps an earlier selector at {key:?}"
                )));
            }
            if !op.planned && (explicit || op.binding.is_some()) {
                selected.operations.push((key.as_str(), op));
            }
        }
    }
    Ok(selected)
}

fn project_uses(
    grant: &Grant,
    provider: &Surface<'_>,
    selected: Vec<&Use>,
    operations: &BTreeSet<&str>,
) -> Result<Vec<MemberUse>, ParseError> {
    let composed = !selected.is_empty() || grant.types.is_some();
    if grant.types.is_some() && provider.planned_component {
        return Err(invalid(
            "SM15 cannot transport types from a planned component",
        ));
    }
    let mut bindings = BTreeSet::new();
    let mut uses = Vec::new();
    let direct = grant
        .uses
        .iter()
        .flat_map(|list| &list.0)
        .chain(selected)
        .map(|used| (used.ty.as_str(), used.members.0.as_slice()));
    let transport = grant
        .types
        .iter()
        .flat_map(|list| &list.0)
        .map(|name| (name.as_str(), &[][..]));
    for (name, members) in direct.chain(transport) {
        let Some(data) = provider
            .types
            .iter()
            .map(|ty| ty.data)
            .find(|ty| ty.name() == name && !ty.is_planned())
        else {
            continue;
        };
        let binding = data.binding().map(|binding| binding.as_str());
        let members: Vec<_> = members
            .iter()
            .map(|member| member.as_str())
            .filter(|member| !planned_member(data, member))
            .collect();
        if let Some(binding) = binding.filter(|_| composed) {
            if !bindings.insert(binding)
                || overlaps_operation(operations, data, binding, members.iter().copied())
            {
                return Err(invalid(format!(
                    "SM15 overlapping grant for type {name:?} on provider {:?}",
                    provider.id
                )));
            }
        }
        uses.push(MemberUse {
            type_name: name.to_owned(),
            type_binding: binding.map(str::to_owned),
            members: members.into_iter().map(str::to_owned).collect(),
        });
    }
    Ok(uses)
}

/// Project one grant against its provider's surface: explicit operation/module/constant ports (`through`),
/// declared operation names (`granted_operations`), narrowed provider type bindings
/// (`type_bindings`), declared member uses (`uses`), and required obligation (`required`).
fn grant_selectors(
    grant: &Grant,
    provider: &Surface<'_>,
    who: &str,
) -> Result<ProjectedGrant, ParseError> {
    let mut through = Vec::new();
    let mut granted_operations = Vec::new();
    let mut seed_types = Vec::new();
    let mut operation_bindings = BTreeSet::new();
    let selected = select(grant, provider)?;
    for (name, op) in selected.operations {
        let Some(binding) = &op.binding else {
            return Err(invalid(format!(
                "SM14: {who} may call {name:?}, which has no explicit binding"
            )));
        };
        if !operation_bindings.insert(binding.as_str()) {
            return Err(invalid(format!(
                "SM3 through operation {name:?} repeats the binding {binding:?}"
            )));
        }
        through.push(binding.clone());
        granted_operations.push(name.to_owned());
        seed_types.extend(op.referenced_types.iter().cloned());
    }
    through.extend(
        grant
            .modules
            .iter()
            .flat_map(|ports| ports.0.iter())
            .map(|port| port.as_str().to_owned()),
    );
    let mut constant_bindings = Vec::new();
    for name in grant.constants.iter().flat_map(|list| &list.0) {
        let binding = provider
            .constants
            .iter()
            .find_map(|(declared, binding)| {
                (!provider.planned_component && declared == name.as_str()).then_some(binding)
            })
            .ok_or_else(|| {
                invalid(format!(
                    "SM14: {who} may read constant {:?}, which has no active explicit binding on {:?}",
                    name.as_str(), provider.id
                ))
            })?;
        if !through.contains(binding) {
            constant_bindings.push(binding.clone());
            through.push(binding.clone());
        }
    }
    let mut seen_through = BTreeSet::new();
    through.retain(|item| seen_through.insert(item.clone()));

    let uses = project_uses(grant, provider, selected.uses, &operation_bindings)?;
    seed_types.extend(uses.iter().map(|used| used.type_name.clone()));

    let type_bindings = transitive_type_bindings(provider, seed_types, &uses);

    Ok(ProjectedGrant {
        through,
        constant_bindings,
        granted_operations,
        type_bindings,
        uses,
        required: matches!(grant.obligation, Some(node::Obligation::Required)),
    })
}

/// Rewrite the grants of every node against the surface of its providers. A grant that reaches no
/// selectable item (neither explicit port nor provider type binding) is dropped: it permits nothing.
pub(crate) fn grants(
    node: &Node6,
    surfaces: &BTreeMap<String, Surface<'_>>,
) -> Result<Option<Vec<Requirement>>, ParseError> {
    let p = parts(node);
    let mut requires = Vec::new();
    for grant in p.requires {
        let provider = surfaces.get(grant.component.as_str()).ok_or_else(|| {
            invalid(format!(
                "component {:?} requires {:?}, which no node declares",
                p.id,
                grant.component.as_str()
            ))
        })?;
        let projected = grant_selectors(grant, provider, p.id)?;
        if p.lifecycle.is_some()
            || grant.lifecycle.is_some()
            || provider.planned_component
            || (projected.through.is_empty() && projected.type_bindings.is_empty())
        {
            continue;
        }
        requires.push(Requirement {
            component: ComponentLabel::wrap(grant.component.as_str().to_owned()),
            rationale: grant.rationale.as_str().to_owned(),
            through: wrap_all(projected.through),
            constant_bindings: projected.constant_bindings,
            granted_operations: projected.granted_operations,
            type_bindings: projected.type_bindings,
            uses: projected.uses,
            required: projected.required,
            decided_by: grant.decided_by.as_ref().map(|by| match by {
                node::DecidedBy::Architect => DecidedBy::Architect,
                node::DecidedBy::Agent => DecidedBy::Agent,
            }),
        });
    }
    Ok((!requires.is_empty()).then_some(requires))
}

#[cfg(test)]
#[path = "grants_tests.rs"]
mod tests;
