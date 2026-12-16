// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Provider surfaces and narrowed grant projection for marker-6 contract trees (AD-3405).
//!
//! A grant with selected operations receives only the provider type bindings referenced (directly
//! or transitively) by those operations' signatures and errors, plus any provider type named in
//! `grant.uses`. `grant.constants` grants only written constant bindings. Their types do not add
//! any grants. An omitted permission never blanket-grants provider types.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::{invalid, ParseError};
use crate::macros::{wrap_all, Wrap};
use crate::model::{ComponentLabel, DecidedBy, Requirement};
use crate::node6::{self, DataType, EnumValue, Grant, Interface, Operation};
use crate::node6_declarations::MemberUse;
use crate::node6_parse::Node6;
use crate::node6_parts::{parts, Parts};
use crate::node6_references::names as type_expr_names;

/// One declared operation on a provider's surface.
struct OperationSurface {
    position: usize,
    planned: bool,
    binding: Option<String>,
    /// Raw type names written in `signature` (`parameters`, `returns`) and `errors`.
    referenced_types: Vec<String>,
}

/// One declared `DataType` on a provider's surface.
struct TypeSurface {
    /// An alias needs its own uses entry, even when a signature mentions it.
    explicit_only: bool,
    planned_methods: BTreeSet<String>,
    binding: Option<String>,
    planned: bool,
    /// Raw type names written in `fields`, carrying `variants`, and `methods`.
    referenced_types: Vec<String>,
}

/// What a provider offers, as the bindings and type references that the projection reads.
#[derive(Default)]
pub(crate) struct Surface {
    /// Provider component id, for resolving qualified `provider_id.Type` references.
    id: String,
    planned_component: bool,
    /// `interface.operation` to its explicit binding and referenced type names.
    operations: BTreeMap<String, OperationSurface>,
    /// Declared `DataType` name to its binding, lifecycle, and referenced type names, in order.
    types: Vec<(String, TypeSurface)>,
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

fn operations(interfaces: &[Interface], surface: &mut Surface) {
    for interface in interfaces {
        for (position, operation) in interface.operations.0.iter().enumerate() {
            let key = format!("{}.{}", interface.id.as_str(), operation.name.as_str());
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

fn data_type_binding(data: &DataType) -> (Option<String>, bool) {
    let (binding, lifecycle) = match data {
        DataType::External { .. } => return (None, false),
        DataType::Alias { binding, .. } => return (Some(binding.as_str().to_owned()), false),
        DataType::Record {
            binding, lifecycle, ..
        }
        | DataType::Enumeration {
            binding, lifecycle, ..
        }
        | DataType::Opaque {
            binding, lifecycle, ..
        } => (binding, lifecycle),
    };
    (
        binding.as_ref().map(|b| b.as_str().to_owned()),
        lifecycle.is_some(),
    )
}

/// The surface of one node.
pub(crate) fn surface(parts: &Parts<'_>) -> Surface {
    let mut surface = Surface {
        id: parts.id.to_owned(),
        planned_component: parts.lifecycle.is_some(),
        ..Surface::default()
    };
    operations(parts.provides, &mut surface);
    for data in parts.types {
        let (binding, planned) = data_type_binding(data);
        if planned {
            surface.planned.extend(binding.clone());
        }
        for method in data.methods().iter().filter(|m| m.lifecycle.is_some()) {
            if let Some(binding) = &method.binding {
                surface.planned.push(binding.as_str().to_owned());
            }
        }
        surface.types.push((
            data.name().to_owned(),
            TypeSurface {
                explicit_only: matches!(data, DataType::Alias { .. }),
                planned_methods: data
                    .methods()
                    .iter()
                    .filter(|m| m.lifecycle.is_some())
                    .map(|m| m.name.as_str().to_owned())
                    .collect(),
                binding,
                planned,
                referenced_types: data_type_references(data),
            },
        ));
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
pub(crate) fn present(surface: &Surface) -> Vec<String> {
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
            .filter(|(_, ty)| !ty.planned)
            .filter_map(|(_, ty)| ty.binding.clone()),
    );
    all.extend(surface.constants.iter().map(|(_, binding)| binding.clone()));
    all.extend(surface.modules.iter().cloned());
    all
}

/// Resolve an unqualified `Name` or qualified `provider_id.Name` to a declared provider `DataType`.
fn resolve_provider_type<'a>(provider: &'a Surface, raw: &str) -> Option<&'a str> {
    let local = match raw.split_once('.') {
        Some((component, name)) if component == provider.id => name,
        Some(_) => return None,
        None => raw,
    };
    provider
        .types
        .iter()
        .find(|(name, ty)| name == local && !ty.planned)
        .map(|(name, _)| name.as_str())
}

/// Active explicit bindings for `seeds` and all provider types transitively referenced by them.
fn transitive_type_bindings(
    provider: &Surface,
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
        let Some((_, ty)) = provider.types.iter().find(|(name, _)| name == &current) else {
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
        .filter(|(name, ty)| {
            !ty.planned
                && visited.contains(name)
                && (!ty.explicit_only || uses.iter().any(|entry| &entry.type_name == name))
        })
        .filter_map(|(_, ty)| ty.binding.as_ref())
        .filter(|binding| binding.contains(':'));
    for binding in active {
        if seen.insert(binding.clone()) {
            bindings.push(binding.clone());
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

/// Resolve SM3 selectors in grant order, with whole interfaces in provider declaration order.
fn selected_operations<'a>(
    grant: &Grant,
    provider: &'a Surface,
) -> Result<Vec<(&'a str, &'a OperationSurface)>, ParseError> {
    let mut seen = BTreeSet::new();
    let mut selected = Vec::new();
    for entry in &grant.through.0 {
        let name = entry.as_str();
        let explicit = name.contains('.');
        let operations = if explicit {
            provider
                .operations
                .get_key_value(name)
                .into_iter()
                .collect()
        } else {
            let prefix = format!("{name}.");
            let mut members: Vec<_> = provider
                .operations
                .range(prefix.clone()..)
                .take_while(|(key, _)| key.starts_with(&prefix))
                .collect();
            members.sort_unstable_by_key(|(_, op)| op.position);
            members
        };
        if operations.is_empty() {
            return Err(invalid(format!(
                "SM3 through {name:?} names no interface or operation that {:?} declares",
                provider.id
            )));
        }
        for (key, op) in operations {
            if !seen.insert(key.as_str()) {
                return Err(invalid(format!(
                    "SM3 through {name:?} overlaps an earlier selector at {key:?}"
                )));
            }
            if !op.planned && (explicit || op.binding.is_some()) {
                selected.push((key.as_str(), op));
            }
        }
    }
    Ok(selected)
}

/// Project one grant against its provider's surface: explicit operation/module/constant ports (`through`),
/// declared operation names (`granted_operations`), narrowed provider type bindings
/// (`type_bindings`), declared member uses (`uses`), and required obligation (`required`).
fn grant_selectors(
    grant: &Grant,
    provider: &Surface,
    who: &str,
) -> Result<ProjectedGrant, ParseError> {
    let mut through = Vec::new();
    let mut granted_operations = Vec::new();
    let mut seed_types = Vec::new();
    let mut operation_bindings = BTreeSet::new();
    for (name, op) in selected_operations(grant, provider)? {
        let Some(binding) = &op.binding else {
            return Err(invalid(format!(
                "SM14: {who} may call {name:?}, which has no explicit binding"
            )));
        };
        if !operation_bindings.insert(binding) {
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

    let uses: Vec<MemberUse> = grant
        .uses
        .iter()
        .flat_map(|list| &list.0)
        .filter_map(|used| {
            let type_name = used.ty.as_str().to_owned();
            let (_, ty) = provider
                .types
                .iter()
                .find(|(name, ty)| name == &type_name && !ty.planned)?;
            let type_binding = ty.binding.clone();
            let members = used
                .members
                .0
                .iter()
                .filter(|member| !ty.planned_methods.contains(member.as_str()))
                .map(|member| member.as_str().to_owned())
                .collect();
            Some(MemberUse {
                type_name,
                type_binding,
                members,
            })
        })
        .collect();
    seed_types.extend(uses.iter().map(|used| used.type_name.clone()));

    let type_bindings = if !grant.through.0.is_empty() || !uses.is_empty() {
        transitive_type_bindings(provider, seed_types, &uses)
    } else {
        Vec::new()
    };

    Ok(ProjectedGrant {
        through,
        constant_bindings,
        granted_operations,
        type_bindings,
        uses,
        required: matches!(grant.obligation, Some(node6::Obligation::Required)),
    })
}

/// Rewrite the grants of every node against the surface of its providers. A grant that reaches no
/// selectable item (neither explicit port nor provider type binding) is dropped: it permits nothing.
pub(crate) fn grants(
    node: &Node6,
    surfaces: &BTreeMap<String, Surface>,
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
                node6::DecidedBy::Architect => DecidedBy::Architect,
                node6::DecidedBy::Agent => DecidedBy::Agent,
            }),
        });
    }
    Ok((!requires.is_empty()).then_some(requires))
}

#[cfg(test)]
#[path = "node6_grants_tests.rs"]
mod tests;
