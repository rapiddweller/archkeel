// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Requires decisions for compiler-written sites and their binding routes.

use std::collections::{BTreeSet, HashMap};

use archkeel_contract::{Component, MemberUse, Requirement};
use archkeel_facts::door::Binding;
use archkeel_model::{
    owner_of, Cause, DoorInventory, Import, Model, OwnedImport, Reason, WrittenCrossing,
    WrittenRoute,
};

use crate::crossing::{any_covered, has_grants, permits_written, publishes_nothing, Crossing};
use crate::violation::{Cited, Violation};

pub(super) fn check_uses(
    rule_id: &str,
    model: &Model,
    doors: &DoorInventory,
    violations: &mut Vec<Violation>,
    holds: &mut Vec<Reason>,
    held_uses: &mut HashMap<String, &'static str>,
) {
    for site in doors.owned_sites(model) {
        let source = site.owned.source;
        let target = site.owned.target;
        if source.id() == target.id() {
            continue;
        }
        let Some(req) = source
            .requires()
            .iter()
            .flat_map(|list| list.iter())
            .find(|r| r.component() == target.label() && !r.uses().is_empty())
        else {
            continue;
        };
        match site.route {
            WrittenRoute::Operation { bindings, .. } => check_written_op(
                rule_id,
                site.owned.import,
                (source, target, req),
                bindings,
                violations,
                holds,
                held_uses,
            ),
            WrittenRoute::Entry {
                module,
                name: Some(member),
                ..
            } => check_written_entry(
                rule_id,
                site.owned.import,
                (source, target, req.uses()),
                (module, member),
                violations,
            ),
            _ => {}
        }
    }
}

fn check_written_op(
    rule_id: &str,
    import: &Import,
    (source, target, grant): (&Component, &Component, &Requirement),
    bindings: &[Binding],
    violations: &mut Vec<Violation>,
    holds: &mut Vec<Reason>,
    held_uses: &mut HashMap<String, &'static str>,
) {
    for used in grant.uses() {
        let Some(type_binding) = used.type_binding.as_deref() else {
            continue;
        };
        let type_qual = type_binding.replacen(':', ".", 1);
        let touches_type = bindings
            .iter()
            .any(|b| format!("{}:{}", b.module, b.name) == type_binding || b.module == type_qual)
            || import.symbol() == Some(used.type_name.as_str());
        if !touches_type {
            continue;
        }
        let members: Vec<&str> = bindings
            .iter()
            .filter(|b| b.module == type_qual)
            .map(|b| b.name.as_str())
            .collect();
        if members.is_empty() {
            let reason = "written site does not identify accessed member for grant.uses";
            holds.push(Cause::Receipt(reason).into());
            held_uses
                .entry(source.label().as_text().to_owned())
                .or_insert(reason);
            continue;
        }
        for member in members {
            let allowed = used.members.iter().any(|u| u == member)
                || grant
                    .operation_and_module_ports()
                    .any(|p| p.as_text() == format!("{type_qual}:{member}"));
            if !allowed {
                violations.push(written_use_violation(
                    rule_id,
                    import,
                    source,
                    target,
                    format!("uses:{}.{member}", used.type_name),
                ));
            }
        }
    }
}

fn check_written_entry(
    rule_id: &str,
    import: &Import,
    (source, target, uses): (&Component, &Component, &[MemberUse]),
    (module, member): (&str, &str),
    violations: &mut Vec<Violation>,
) {
    for used in uses {
        let Some(type_binding) = used.type_binding.as_deref() else {
            continue;
        };
        let type_qual = type_binding.replacen(':', ".", 1);
        if module == type_qual && !used.members.iter().any(|m| m == member) {
            violations.push(written_use_violation(
                rule_id,
                import,
                source,
                target,
                format!("uses:{}.{member}", used.type_name),
            ));
        }
    }
}

fn written_use_violation(
    rule_id: &str,
    import: &Import,
    source: &Component,
    target: &Component,
    symbol: String,
) -> Violation {
    let (vid, rule, cited) = Cited::of(rule_id, import);
    Violation::Unrequired {
        id: vid,
        rule,
        cited,
        source_component: source.label().as_text().to_owned(),
        target_component: target.label().as_text().to_owned(),
        has_grant: true,
        symbol: Some(symbol),
    }
}

pub(super) fn grant<'m>(
    model: &'m Model,
    crossing: &Crossing<'m>,
) -> Option<(&'m Component, Option<String>, bool)> {
    let (source, target) = (crossing.source, crossing.target);
    let (module, symbol) = (crossing.import.target_module(), crossing.import.symbol());
    if let Some((op, u)) = crate::crossing::find_req_match(model, source, target, None, |port| {
        crate::crossing::port_matches(port, module, symbol, true).or_else(|| {
            symbol
                .is_none()
                .then(|| port.split_once(':').is_some_and(|(m, _)| m == module))
        })
    })
    .or_else(|| {
        crate::crossing::published_names(target, module).find_map(|pub_name| {
            crate::crossing::find_req_match(model, source, target, None, |p| {
                crate::crossing::port_matches(p, module, Some(pub_name), true)
            })
        })
    }) {
        return Some((target, op, u));
    }
    let doors = model
        .graph()
        .evidence_all()
        .into_iter()
        .filter_map(|g| g.written_doors());
    for door_inv in doors {
        for site in door_inv.owned_sites(model) {
            if site.owned.import.id() != crossing.import.id() {
                continue;
            }
            if let Some(found) = site_route_grant(model, source, target, module, site.route) {
                return Some(found);
            }
        }
    }
    None
}

fn binding_req_match<'m>(
    model: &Model,
    caller: &'m Component,
    publisher: &'m Component,
    module: &str,
    binding: &Binding,
) -> Option<(&'m Component, Option<String>, bool)> {
    if permits_written(
        model,
        caller,
        publisher,
        module,
        Some(&binding.name),
        false,
        binding.exposed,
    ) != Some(true)
    {
        return None;
    }
    crate::crossing::find_req_match(model, caller, publisher, None, |port| {
        if !binding.exposed && !port.contains(':') {
            return Some(false);
        }
        crate::crossing::port_matches(port, module, Some(&binding.name), true)
    })
    .map(|(op, u)| (publisher, op, u))
}

fn site_route_grant<'m>(
    model: &'m Model,
    caller: &'m Component,
    provider: &'m Component,
    module: &str,
    route: WrittenRoute<'_>,
) -> Option<(&'m Component, Option<String>, bool)> {
    match route {
        WrittenRoute::Operation {
            facade, bindings, ..
        } => {
            let matches_wanted = |binding: &&Binding| match facade {
                Some(facade) if bindings.iter().any(|b| b.module == facade) => {
                    binding.module == facade
                }
                _ => binding.module == module,
            };
            bindings.iter().filter(matches_wanted).find_map(|binding| {
                let publisher =
                    owner_of(model, &binding.module).and_then(|id| model.component_by_id(id))?;
                binding_req_match(model, caller, publisher, &binding.module, binding)
            })
        }
        WrittenRoute::Implementation(bindings) => bindings
            .iter()
            .filter(|binding| binding.module == module)
            .find_map(|binding| binding_req_match(model, caller, provider, module, binding)),
        _ => None,
    }
}

pub(super) fn crossings<'m>(model: &'m Model, doors: &'m DoorInventory) -> Vec<Crossing<'m>> {
    let mut seen = BTreeSet::new();
    doors
        .owned_sites(model)
        .filter_map(|site| crossing(model, site))
        .filter(|site| seen.insert((site.import.id(), site.permission, site.written_cause)))
        .collect()
}

fn crossing<'m>(model: &Model, site: WrittenCrossing<'m>) -> Option<Crossing<'m>> {
    let OwnedImport {
        import,
        source,
        target,
    } = site.owned;
    if source == target && !matches!(site.route, WrittenRoute::Unresolved(_)) {
        return None;
    }
    let (permission, written_cause) = match site.route {
        WrittenRoute::Entry {
            module,
            name,
            prefix,
            resolved,
            exposed,
        } => (
            (resolved || publishes_nothing(target))
                .then(|| permits_written(model, source, target, module, name, prefix, exposed))
                .flatten(),
            None,
        ),
        WrittenRoute::Implementation(bindings) => (
            implementation(model, source, target, import.target_module(), bindings),
            None,
        ),
        WrittenRoute::Operation {
            facade,
            bindings,
            through_impl,
        } => {
            let implementation_permission = if through_impl && facade.is_none() {
                implementation(model, source, target, import.target_module(), bindings)
            } else {
                Some(false)
            };
            let permission = if implementation_permission == Some(true) {
                Some(true)
            } else {
                any_covered([
                    implementation_permission,
                    operation(
                        model,
                        source,
                        target,
                        import.target_module(),
                        facade,
                        bindings,
                    ),
                ])
            };
            (permission, None)
        }
        WrittenRoute::Unresolved(cause) => (None, Some(cause)),
    };
    Some(Crossing {
        import,
        source,
        target,
        permission,
        written_cause,
        from_written_doors: true,
    })
}

fn implementation(
    model: &Model,
    caller: &Component,
    provider: &Component,
    module: &str,
    bindings: &[Binding],
) -> Option<bool> {
    any_covered(
        std::iter::once(permits_written(
            model, caller, provider, module, None, false, false,
        ))
        .chain(
            bindings
                .iter()
                .filter(|binding| binding.module == module)
                .map(|binding| {
                    permits_written(
                        model,
                        caller,
                        provider,
                        module,
                        Some(&binding.name),
                        false,
                        binding.exposed,
                    )
                }),
        ),
    )
}

fn operation(
    model: &Model,
    caller: &Component,
    provider: &Component,
    module: &str,
    facade: Option<&str>,
    bindings: &[Binding],
) -> Option<bool> {
    let allowed = |binding: &Binding| {
        let publisher = owner_of(model, &binding.module).and_then(|id| model.component_by_id(id));
        publisher.map_or(Some(false), |publisher| {
            permits_written(
                model,
                caller,
                publisher,
                &binding.module,
                Some(&binding.name),
                false,
                binding.exposed,
            )
        })
    };
    if let Some(facade) = facade {
        owner_of(model, facade)?;
        let at_facade = |binding: &&Binding| binding.module == facade;
        // A facade that binds none of the owner's names did not publish the owner (a returned `impl
        // Trait`, or a type that the facade does not re-export): the route is known, and the owner's
        // own module decides with its own grant. A binding elsewhere (an unrelated re-export) lends none.
        let wanted = |binding: &&Binding| {
            if bindings.iter().any(|b| b.module == facade) {
                at_facade(binding)
            } else {
                binding.module == module
            }
        };
        return any_covered(bindings.iter().filter(wanted).map(allowed));
    }
    let at_module = any_covered(
        bindings
            .iter()
            .filter(|binding| binding.module == module)
            .map(allowed),
    );
    if at_module == Some(true) {
        return Some(true);
    }
    if at_module.is_none() || any_covered(bindings.iter().map(allowed)) != Some(false) {
        return None;
    }
    if bindings.is_empty() && !publishes_nothing(provider) && has_grants(caller) {
        None
    } else {
        Some(false)
    }
}

#[cfg(test)]
#[path = "requires_written_tests.rs"]
mod tests;
