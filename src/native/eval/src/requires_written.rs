// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Requires decisions for compiler-written sites and their binding routes.

use std::collections::BTreeSet;

use archkeel_contract::Component;
use archkeel_facts::door::Binding;
use archkeel_model::{owner_of, DoorInventory, Model, OwnedImport, WrittenCrossing, WrittenRoute};

use crate::crossing::{has_grants, permits_written, publishes_nothing, Crossing, Permission};

pub(super) const MISSING_MEMBER: &str =
    "written site does not identify accessed member for grant.uses";

fn member_permission<'m>(permission: Permission<'m>, route: &WrittenRoute<'m>) -> Permission<'m> {
    let Permission::Granted(provider, port, grant) = permission else {
        return permission;
    };
    if grant.uses().is_empty() {
        return permission;
    }
    let (used, member) = match *route {
        WrittenRoute::Operation {
            member, bindings, ..
        } => {
            // A module port can authorize the route without authorizing every member.
            let mut types = grant.type_bindings().iter().filter(|ty| {
                *ty == port
                    || ty.split_once(':').is_some_and(|(module, name)| {
                        archkeel_model::in_scope(module, port)
                            && bindings
                                .iter()
                                .any(|b| b.module == module && b.name == name)
                    })
            });
            let Some(binding) = types.next() else {
                return permission;
            };
            if types.next().is_some() {
                return Permission::MissingMember;
            }
            // A type reached through another signature need not grant any members.
            let Some(used) = grant
                .uses()
                .iter()
                .find(|u| u.type_binding.as_ref() == Some(binding))
            else {
                return Permission::MissingMember;
            };
            let Some(member) = member else {
                return Permission::MissingMember;
            };
            (used, member)
        }
        WrittenRoute::Entry {
            module,
            name: Some(member),
            ..
        } => {
            let Some(used) = grant.uses().iter().find(|u| {
                u.type_binding
                    .as_deref()
                    .is_some_and(|b| b.replacen(':', ".", 1) == module)
            }) else {
                return permission;
            };
            (used, member)
        }
        _ => return permission,
    };
    if used.members.iter().any(|m| m == member) {
        permission
    } else {
        if matches!(route, WrittenRoute::Operation { .. }) {
            let Some(binding) = &used.type_binding else {
                return Permission::MissingMember;
            };
            let operation = format!("{}:{member}", binding.replacen(':', ".", 1));
            if grant
                .operation_and_module_ports()
                .any(|p| p.as_text() == operation)
            {
                return permission;
            }
        }
        Permission::DeniedMember(provider, &used.type_name, member)
    }
}

pub(super) fn crossings<'m>(model: &'m Model, doors: &'m DoorInventory) -> Vec<Crossing<'m>> {
    let mut checked = BTreeSet::new();
    let mut denied = BTreeSet::new();
    doors
        .owned_sites(model)
        .filter_map(|site| crossing(model, &site))
        .filter(|site| match site.permission {
            // Access decisions are deduplicated with their complete grant provenance.
            Permission::Granted(..) | Permission::MissingMember => true,
            Permission::Checked(verdict) => {
                checked.insert((site.import.id(), verdict, site.written_cause))
            }
            Permission::DeniedMember(provider, ty, member) => {
                denied.insert((site.import.id(), provider.label().as_text(), ty, member))
            }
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
            ..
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
        permission: member_permission(permission, &site.route),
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
