// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The symbol bindings and coverage used by the UML comparison (AD-512).

use archkeel_contract::{Entity, EntityKind, PresenceKind};

use crate::graph::Graph;
use crate::interface::opaque_surface;
use crate::reason::AbsentSymbol;
use crate::symbols;
use crate::uml_facts::UmlFacts;

const TYPE_ONLY: &[EntityKind] = &[EntityKind::Interface, EntityKind::TypeAlias];
const VALUE_ONLY: &[EntityKind] = &[
    EntityKind::Method,
    EntityKind::Function,
    EntityKind::Attribute,
    EntityKind::Constant,
    EntityKind::Binding,
    EntityKind::EnumLiteral,
];
/// `_matches`: the observed entities that a target entity names, or the cause that the symbol
/// table cannot decide it.
pub(crate) fn matches<'s>(
    facts: &UmlFacts<'s>,
    wanted: &Entity,
) -> Result<Vec<&'s symbols::Entity>, String> {
    let table = facts.symbols()?;
    if wanted.language() != facts.language {
        return Ok(Vec::new());
    }
    let kind = *wanted.kind();
    let namespace = matches!(kind, EntityKind::Module | EntityKind::Package);
    // A profile with a type and a value namespace keeps them apart.
    let excluded = match (facts.namespaces, TYPE_ONLY.contains(&kind)) {
        (true, true) => VALUE_ONLY,
        (true, false) if VALUE_ONLY.contains(&kind) => TYPE_ONLY,
        _ => &[],
    };
    let referenced = *wanted.presence() == PresenceKind::Referenced;
    let mut found: Vec<&symbols::Entity> = table
        .matching(wanted.qualified_name())
        .into_iter()
        .map(|index| &table.entities[index])
        .filter(|item| item.defined || referenced)
        .filter(|item| {
            if namespace {
                item.kind == kind
            } else {
                !matches!(item.kind, EntityKind::Module | EntityKind::Package)
            }
        })
        .filter(|item| !excluded.contains(&item.kind))
        .collect();
    let member = |kind: EntityKind| matches!(kind, EntityKind::Attribute | EntityKind::Binding);
    if kind == EntityKind::EnumLiteral {
        // A field or a value binding alone does not prove a member of an enum.
        found.retain(|item| !member(item.kind));
    } else if member(kind) && found.iter().any(|item| item.kind == kind) {
        found.retain(|item| item.kind == kind || !member(item.kind));
    }
    Ok(found)
}

/// The name of a symbol that the inventory lacks, and why its module may have no symbol record:
/// the cause that an import states for the module (#2089). The survey writes no symbol record
/// for a module with an opaque surface, and an import of it states that cause.
pub(crate) fn absent(graph: &Graph, symbol: &str) -> AbsentSymbol {
    let module = Graph::module_rows(graph)
        .map(|(_, module)| module.name())
        .filter(|name| {
            symbol
                .strip_prefix(name)
                .is_some_and(|rest| rest.starts_with('.'))
        })
        .max_by_key(|name| name.len());
    // The import of the module itself states the cause; the cause may sit on a module of its route.
    let cause = module.and_then(|name| {
        graph
            .imports()
            .iter()
            .filter(|import| import.target_module() == name)
            .find_map(opaque_surface)
    });
    AbsentSymbol {
        symbol: symbol.to_owned(),
        module: module.map(str::to_owned),
        cause: cause.cloned(),
    }
}
