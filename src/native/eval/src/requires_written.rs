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

use crate::crossing::{has_grants, permits_written, publishes_nothing, Crossing, Permission};
use crate::violation::{Cited, Violation};

pub(super) fn check_uses(
    rule_id: &str,
    model: &Model,
    doors: &DoorInventory,
    violations: &mut Vec<Violation>,
    holds: &mut Vec<Reason>,
    held_sites: &mut HashMap<String, &'static str>,
) {
    for site in doors.owned_sites(model) {
        let source = site.owned.source;
        let target = site.owned.target;
        if source.id() == target.id() {
            continue;
        }
        // A re-export can make the granting component different from the
        // physical owner. Check the same requirement that authorized the path.
        let (target, req, port) = match crossing(model, &site).map(|c| c.permission) {
            Some(Permission::Granted(provider, port, grant)) => (provider, grant, Some(port)),
            _ => {
                let Some(req) = source
                    .requires()
                    .iter()
                    .flatten()
                    .find(|r| r.component() == target.label() && !r.uses().is_empty())
                else {
                    continue;
                };
                (target, req, None)
            }
        };
        if req.uses().is_empty() {
            continue;
        }
        match site.route {
            WrittenRoute::Operation { bindings, .. } => {
                let import = site.owned.import;
                if !missing_member(
                    rule_id,
                    import,
                    (source, target, req),
                    port,
                    bindings,
                    violations,
                ) {
                    continue;
                }
                let reason = "written site does not identify accessed member for grant.uses";
                holds.push(Cause::Receipt(reason).into());
                // Other imports of the same type do not inherit this missing member.
                for id in import.evidence() {
                    held_sites.entry(id.clone()).or_insert(reason);
                }
            }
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

fn missing_member(
    rule_id: &str,
    import: &Import,
    (source, target, grant): (&Component, &Component, &Requirement),
    port: Option<&str>,
    bindings: &[Binding],
    violations: &mut Vec<Violation>,
) -> bool {
    // A type reached through another signature can be named without a
    // grant for any of its members.
    let mut missing = port.is_some_and(|port| {
        grant.type_bindings().iter().any(|binding| binding == port)
            && !grant
                .uses()
                .iter()
                .any(|u| u.type_binding.as_deref() == Some(port))
    });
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
        missing |= members.is_empty();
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
    missing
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

pub(super) fn crossings<'m>(model: &'m Model, doors: &'m DoorInventory) -> Vec<Crossing<'m>> {
    let mut seen = BTreeSet::new();
    doors
        .owned_sites(model)
        .filter_map(|site| crossing(model, &site))
        .filter(|site| {
            seen.insert((
                site.import.id(),
                site.permission.verdict(),
                site.written_cause,
            ))
        })
        .collect()
}

fn crossing<'m>(model: &'m Model, site: &WrittenCrossing<'m>) -> Option<Crossing<'m>> {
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
            if resolved || publishes_nothing(target) {
                permits_written(model, source, target, module, name, prefix, exposed)
            } else {
                Permission::Checked(None)
            },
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
                Permission::Checked(Some(false))
            };
            let permission = if implementation_permission.verdict() == Some(true) {
                implementation_permission
            } else {
                Permission::first([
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
        WrittenRoute::Unresolved(cause) => (Permission::Checked(None), Some(cause)),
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

fn implementation<'a>(
    model: &'a Model,
    caller: &'a Component,
    provider: &'a Component,
    module: &str,
    bindings: &[Binding],
) -> Permission<'a> {
    Permission::first(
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

fn operation<'a>(
    model: &'a Model,
    caller: &'a Component,
    provider: &'a Component,
    module: &str,
    facade: Option<&str>,
    bindings: &[Binding],
) -> Permission<'a> {
    let allowed = |binding: &Binding| {
        let publisher = owner_of(model, &binding.module).and_then(|id| model.component_by_id(id));
        publisher.map_or(Permission::Checked(Some(false)), |publisher| {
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
        if owner_of(model, facade).is_none() {
            return Permission::Checked(None);
        }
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
        return Permission::first(bindings.iter().filter(wanted).map(allowed));
    }
    let at_module = Permission::first(
        bindings
            .iter()
            .filter(|binding| binding.module == module)
            .map(allowed),
    );
    if at_module.verdict() == Some(true) {
        return at_module;
    }
    if at_module.verdict().is_none()
        || Permission::first(bindings.iter().map(allowed)).verdict() != Some(false)
    {
        return Permission::Checked(None);
    }
    if bindings.is_empty() && !publishes_nothing(provider) && has_grants(caller) {
        Permission::Checked(None)
    } else {
        Permission::Checked(Some(false))
    }
}

#[cfg(test)]
#[path = "requires_written_tests.rs"]
mod tests;
