// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The scope assessments of a UML target (`_scope_assessments` and
//! `_closed_relationship_assessments` of `check/uml_compare.py`, AD-494).

use archkeel_contract::{
    CompletenessMode, Entity, EntityKind, RelationshipKind, Target, TargetScope,
};

use archkeel_model::{symbol_module_id, Resolved, UmlFacts};

use crate::uml_scope_symbols::Observed;

use crate::uml_assessment::{Assessed, UmlDiff};

/// The assessments of one scope.
pub(crate) fn scope(facts: &UmlFacts<'_>, target: &Target, item: &TargetScope) -> Vec<Assessed> {
    let imports = item
        .relationship_kinds()
        .contains(&RelationshipKind::Imports);
    let mut holds = Vec::new();
    if imports {
        holds.extend(crate::written_coverage::import_gap(facts.graph()).map(Assessed::Unknown));
    }
    let Some(owner) = target.entity(item.scope_id()) else {
        holds.push(Assessed::Unknown("scope entity".to_owned()));
        return holds;
    };
    let name = owner.qualified_name();
    let observed = match observed(facts, owner) {
        Ok(observed) => observed,
        Err(cause) => {
            holds.push(Assessed::Unknown(cause));
            return holds;
        }
    };
    let module = *owner.kind() == EntityKind::Module;
    if imports {
        let unresolved = facts
            .unresolved_imports()
            .filter(|(_, import)| within(name, module, import.source_module()));
        holds.extend(
            crate::written_coverage::unresolved_reason(unresolved)
                .map(|reason| Assessed::Unknown(reason.to_string())),
        );
    }
    if *item.mode() == CompletenessMode::Open {
        if holds.is_empty() {
            holds.push(Assessed::Pass);
        }
        return holds;
    }
    let symbol_kinds: Vec<EntityKind> = item
        .entity_kinds()
        .iter()
        .copied()
        .filter(|kind| !matches!(kind, EntityKind::Module | EntityKind::Package))
        .collect();
    let site_kinds: Vec<RelationshipKind> = item
        .relationship_kinds()
        .iter()
        .copied()
        .filter(|kind| *kind != RelationshipKind::Imports)
        .collect();
    let symbol_owner = !matches!(
        owner.kind(),
        EntityKind::Module | EntityKind::Component | EntityKind::Package
    );
    let mut extras = Vec::new();
    if item.entity_kinds().contains(&EntityKind::Module) && !symbol_owner {
        extras.extend(extra_modules(
            facts,
            target,
            owner.id().as_text(),
            name,
            module,
        ));
    }
    if imports && !symbol_owner {
        extras.extend(extra_edges(
            facts,
            target,
            owner.id().as_text(),
            name,
            module,
        ));
    }
    let scoped = (owner, &observed);
    if !symbol_kinds.is_empty() {
        match crate::uml_scope_symbols::extra_symbols(facts, target, scoped, &symbol_kinds) {
            Ok(found) => extras.extend(found),
            Err(cause) => holds.push(Assessed::Unknown(cause)),
        }
    }
    if !site_kinds.is_empty() {
        match crate::uml_scope_symbols::extra_sites(facts, target, scoped, &site_kinds) {
            Ok(found) => {
                for assessed in found {
                    match assessed {
                        Assessed::Fail(diff) => extras.push(diff),
                        other => holds.push(other),
                    }
                }
            }
            Err(cause) => holds.push(Assessed::Unknown(cause)),
        }
    }
    if extras.is_empty() && holds.is_empty() {
        holds.push(complete(facts, item, symbol_owner.then_some(&observed)));
    }
    extras
        .into_iter()
        .map(Assessed::Fail)
        .chain(holds)
        .collect()
}

/// A closed scope without an unlisted element: PASS when the facts show that no other element
/// can exist (AD-747), else UNKNOWN with the cause.
fn complete(facts: &UmlFacts<'_>, item: &TargetScope, owner: Option<&Observed>) -> Assessed {
    let owner = match owner {
        Some(Observed::Parent(id)) => Some(id.as_str()),
        Some(Observed::Prefix(_)) | None => None,
    };
    let proof = crate::uml_inventory::kinds(owner, item).and_then(|owner| {
        let table = facts.symbols()?;
        table
            .check_member_inventory(owner, item.entity_kinds())
            .map_err(|detail| crate::uml_inventory::cause(&detail))
    });
    match proof {
        Ok(()) => Assessed::Pass,
        Err(cause) => Assessed::Unknown(cause),
    }
}

/// `_scope`: the one observed entity of a scope, or the cause that there is not one.
fn observed(facts: &UmlFacts<'_>, owner: &Entity) -> Result<Observed, String> {
    let name = owner.qualified_name();
    let module = match owner.kind() {
        EntityKind::Module => true,
        EntityKind::Component | EntityKind::Package => false,
        _ => {
            let found = facts.matching(owner)?;
            return match found.as_slice() {
                [actual] => Ok(Observed::Parent(actual.id.clone())),
                _ => Err("scope without one definition".to_owned()),
            };
        }
    };
    if found(facts, owner, module) != 1 {
        return Err("scope without one module or package".to_owned());
    }
    let graph = facts.graph();
    let package = !module && graph.package_names().any(|package| package == name);
    Ok(if package {
        Observed::Prefix(name.to_owned())
    } else {
        Observed::Parent(symbol_module_id(name))
    })
}

/// `_scope`: the number of observed entities of a scope. A module scope counts the modules of
/// its name and a package scope the packages. Only a component scope falls back to the modules
/// when no package has its name.
fn found(facts: &UmlFacts<'_>, owner: &Entity, module: bool) -> usize {
    let name = owner.qualified_name();
    let modules = facts.modules(owner).len();
    if module || !owner.in_domain(facts.graph().observed().analysis()) {
        return modules;
    }
    let named = facts
        .graph()
        .package_names()
        .filter(|package| *package == name)
        .count();
    match owner.kind() {
        EntityKind::Component if named == 0 => modules,
        _ => named,
    }
}

/// `_within`: a module scope holds its own module; a package or component scope holds the
/// modules below its name.
pub(crate) fn within(scope: &str, module_scope: bool, name: &str) -> bool {
    if module_scope {
        name == scope
    } else {
        name.strip_prefix(scope)
            .is_some_and(|rest| rest.starts_with('.'))
    }
}

/// The explicitly declared module of an entity, if its parent chain names one.
pub(crate) fn definition_module<'a>(target: &'a Target, mut entity: &'a Entity) -> Option<&'a str> {
    for _ in target.entities() {
        if *entity.kind() == EntityKind::Module {
            return Some(entity.qualified_name());
        }
        entity = target.entity(entity.parent_id().as_ref()?)?;
    }
    None
}

/// The modules in the scope that the target does not list as module entities.
fn extra_modules(
    facts: &UmlFacts<'_>,
    target: &Target,
    subject: &str,
    scope: &str,
    module_scope: bool,
) -> Vec<UmlDiff> {
    let listed = |name: &str| {
        target
            .entities()
            .iter()
            .any(|item| *item.kind() == EntityKind::Module && item.qualified_name() == name)
    };
    facts
        .graph()
        .module_rows()
        .map(|(_, module)| module)
        .filter(|module| module.name() != scope || !module_scope)
        .filter(|module| within(scope, module_scope, module.name()) && !listed(module.name()))
        .map(|module| UmlDiff {
            subject: subject.to_owned(),
            fact: module.name().to_owned(),
            cause: "closed scope holds an unlisted module",
            evidence: vec![module.evidence().to_owned()],
        })
        .collect()
}

/// The resolved import edges from the scope that no `imports` relationship of the target lists.
fn extra_edges(
    facts: &UmlFacts<'_>,
    target: &Target,
    subject: &str,
    scope: &str,
    module_scope: bool,
) -> Vec<UmlDiff> {
    let name_of = |id| {
        target
            .entity(id)
            .map(|item| item.qualified_name().to_owned())
    };
    let listed: Vec<(String, String)> = target
        .relationships()
        .iter()
        .filter(|edge| *edge.kind() == RelationshipKind::Imports)
        .filter_map(|edge| {
            let end = edge.target_id().as_ref()?;
            Some((name_of(edge.source_id())?, name_of(end)?))
        })
        .collect();
    facts
        .graph()
        .imports()
        .iter()
        .filter(|import| *import.resolved() == Resolved::Local)
        .filter(|import| within(scope, module_scope, import.source_module()))
        .filter(|import| {
            !listed
                .iter()
                .any(|(from, to)| *from == import.source_module() && *to == import.target_module())
        })
        .map(|import| UmlDiff {
            subject: subject.to_owned(),
            fact: format!("{} -> {}", import.source_module(), import.target_module()),
            cause: "closed scope holds an unlisted import",
            evidence: import.evidence().to_vec(),
        })
        .collect()
}
