// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Requires decisions for compiler-written sites and their binding routes.

use std::collections::BTreeSet;

use archkeel_contract::Component;
use archkeel_facts::door::Binding;
use archkeel_model::{
    owner_of, DoorInventory, Model, OwnedImport, SignatureRelation, WrittenCrossing, WrittenRoute,
};

use crate::crossing::{
    has_grants, permits_written, published_path, publishes_nothing, Crossing, Permission,
};

const MISSING_MEMBER: Permission<'static> =
    Permission::MissingMember("written site does not identify accessed member for grant.uses");

/// The unresolved operand that the collector kept for an imported alias.
pub(super) fn alias_cause(model: &Model, c: &Crossing<'_>) -> Option<&'static str> {
    let binding = format!("{}:{}", c.import.target_module(), c.import.symbol()?);
    match model.related_declaration(Some(&binding)) {
        SignatureRelation::Matched(entity) => entity.alias_gap.map(|gap| gap.as_str()),
        // Without the table the caller states its own UNKNOWN reason for the route.
        SignatureRelation::NoSymbolTable(_)
        | SignatureRelation::BindingMissing
        | SignatureRelation::UnprovenBinding { .. }
        | SignatureRelation::NoObserved { .. }
        | SignatureRelation::Ambiguous(_)
        | SignatureRelation::ObservedIncomplete(_) => None,
    }
}

pub(super) fn undecided_reason(model: &Model, c: &Crossing<'_>) -> &'static str {
    if let Some(cause) = alias_cause(model, c) {
        return cause;
    }
    match c.permission {
        Permission::MissingMember(reason) => reason,
        Permission::UnprovenRoute => {
            "a grant matches another type path, but the written route is unproven"
        }
        _ if c.written_cause.is_some() => "written site does not resolve cross-component port",
        _ if c.import.written_binding() == Some(false) => {
            "the import has no proven unique binding or origin"
        }
        _ if c.import.selected_impl() => "published implementation without a granted port",
        _ => "incomplete import or port evidence",
    }
}

fn member_permission<'m>(
    model: &'m Model,
    permission: Permission<'m>,
    route: &WrittenRoute<'m>,
) -> Permission<'m> {
    let Permission::Granted(provider, port, grant) = permission else {
        return permission;
    };
    if grant.type_bindings().is_empty() {
        return permission;
    }
    let (binding, member) = match *route {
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
                return MISSING_MEMBER;
            }
            let Some(member) = member else {
                // A direct nominal reference with no selected member establishes
                // only the type port. A facade cannot attest to an unknown member.
                if crate::selection::static_structure(model.contract())
                    && port == binding
                    && matches!(route, WrittenRoute::Operation { facade: None, bindings, .. }
                        if bindings.iter().any(|b| nominal_definition(b) && b.exposed &&
                           binding.split_once(':') == Some((&b.module, &b.name))))
                {
                    return permission;
                }
                return MISSING_MEMBER;
            };
            let operation = format!("{}:{member}", binding.replacen(':', ".", 1));
            if let Some((_, name)) = grant
                .through()
                .iter()
                .zip(grant.granted_operations())
                .find(|(p, _)| p.as_text() == operation)
            {
                return Permission::Granted(provider, name, grant);
            }
            (binding, member)
        }
        WrittenRoute::Entry {
            module,
            name: Some(member),
            ..
        } => {
            let Some(binding) = grant
                .type_bindings()
                .iter()
                .find(|b| b.replacen(':', ".", 1) == module)
            else {
                return permission;
            };
            (binding, member)
        }
        _ => return permission,
    };
    if let Some(used) = grant
        .uses()
        .iter()
        .find(|u| u.type_binding.as_ref() == Some(binding))
    {
        // Reading a field does not authorize an operation with the same spelling.
        if crate::selection::static_structure(model.contract())
            && matches!(route, WrittenRoute::Operation { field: false, .. })
            && model.declared_types().iter().any(|ty| {
                ty.component == provider.label().as_text()
                    && ty.binding == used.type_binding
                    && ty.fields.iter().any(|f| f.name == member)
            })
        {
            return Permission::DeniedMember(provider, &used.type_name, member);
        }
        return if used.members.iter().any(|m| m == member) {
            Permission::GrantedMember(provider, port, &used.type_name, member)
        } else {
            Permission::DeniedMember(provider, &used.type_name, member)
        };
    }
    // A signature permits transport. It does not grant the fields of the nested type.
    let mut declarations = model.declared_types().iter().filter(|ty| {
        ty.component == provider.label().as_text()
            && ty.lifecycle.is_none()
            && ty.binding.as_ref() == Some(binding)
    });
    match (declarations.next(), declarations.next()) {
        (Some(ty), None) => Permission::DeniedMember(provider, &ty.name, member),
        _ => MISSING_MEMBER,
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
            Permission::Granted(..)
            | Permission::GrantedMember(..)
            | Permission::MissingMember(_) => true,
            Permission::Checked(_) | Permission::UnprovenRoute => checked.insert((
                site.import.id(),
                site.permission.verdict(),
                site.written_cause,
                matches!(site.permission, Permission::UnprovenRoute),
            )),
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
                let permission =
                    permits_written(model, source, target, module, name, prefix, exposed);
                member_permission(model, permission, &site.route)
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
            field: true,
            field_public,
            bindings,
            member,
            ..
        } => (
            field_permission(model, source, target, bindings, member, field_public),
            None,
        ),
        WrittenRoute::Operation {
            facade,
            bindings,
            through_impl,
            member,
            ..
        } => {
            let implementation_permission = if through_impl && facade.is_none() {
                implementation(model, source, target, import.target_module(), bindings)
            } else {
                Permission::Checked(Some(false))
            };
            let external = facade.filter(|path| {
                owner_of(model, path).and_then(|id| model.component_by_id(id)) != Some(source)
            });
            let nominal = crate::selection::static_structure(model.contract())
                .then(|| named_owner(model, source, target, external, bindings))
                .flatten();
            let permission = if let Some(selected) = nominal {
                selected
            } else if implementation_permission.verdict() == Some(true) {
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
            // A local alias adds no second component boundary.
            let route = WrittenRoute::Operation {
                bindings,
                through_impl,
                field: false,
                field_public: None,
                facade: if nominal.is_some() { external } else { facade },
                member,
            };
            (member_permission(model, permission, &route), None)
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

fn field_permission<'m>(
    model: &'m Model,
    caller: &'m Component,
    provider: &'m Component,
    bindings: &[Binding],
    member: Option<&'m str>,
    public: Option<bool>,
) -> Permission<'m> {
    if publishes_nothing(provider)
        || !caller
            .requires()
            .iter()
            .flatten()
            .any(|r| r.component() == provider.label())
    {
        return Permission::Checked(Some(false));
    }
    let Some(member) = member else {
        return MISSING_MEMBER;
    };
    let published = bindings.iter().filter(|b| {
        owner_of(model, &b.module).and_then(|id| model.component_by_id(id)) == Some(provider)
            && published_path(provider, &b.module, Some(&b.name), false, b.exposed)
    });
    let mut published = nominal_candidates(model, published);
    let binding = match (published.next(), published.next()) {
        (Some(binding), None) if binding.exposed => binding,
        // No resolution of this field can turn a factory-only grant into a member grant.
        (None, _)
            if !caller.requires().iter().flatten().any(|r| {
                r.component() == provider.label()
                    && r.uses()
                        .iter()
                        .any(|u| u.projection || u.members.iter().any(|m| m == member))
            }) =>
        {
            return Permission::Checked(Some(false))
        }
        _ => return Permission::Checked(None),
    };
    let permission = permits_written(
        model,
        caller,
        provider,
        &binding.module,
        Some(&binding.name),
        false,
        binding.exposed,
    );
    let Permission::Granted(_, _, grant) = permission else {
        return permission;
    };
    let mut types = model.declared_types().iter().filter(|ty| {
        ty.component == provider.label().as_text()
            && ty.lifecycle.is_none()
            && ty.binding.as_deref().and_then(|b| b.split_once(':'))
                == Some((&binding.module, &binding.name))
    });
    let (Some(ty), None) = (types.next(), types.next()) else {
        return MISSING_MEMBER;
    };
    if let Some(used) = grant
        .uses()
        .iter()
        .find(|u| u.type_binding == ty.binding && u.type_name == ty.name)
    {
        let allowed = if used.projection {
            let Some(public) = public else {
                return Permission::MissingMember(
                    "field visibility is missing; collect compiler evidence for the projection",
                );
            };
            public
        } else {
            ty.fields.iter().any(|f| f.name == member) && used.members.iter().any(|m| m == member)
        };
        if let Some(port) = used.type_binding.as_deref().filter(|_| allowed) {
            return Permission::GrantedMember(provider, port, &ty.name, member);
        }
    }
    Permission::DeniedMember(provider, &ty.name, member)
}

fn nominal_definition(b: &Binding) -> bool {
    !b.identity.is_empty() && b.original_identity.as_ref() == Some(&b.identity)
}

// Operations belong to a compiler identity. A type alias is a separate
// entry, checked at its own import. Never use a diagnostic name to pick
// between two exports or assume that a missing original ID means an alias.
fn nominal_candidates<'a>(
    model: &Model,
    bindings: impl Iterator<Item = &'a Binding> + Clone,
) -> impl Iterator<Item = &'a Binding> {
    let narrow = crate::selection::static_structure(model.contract())
        && bindings.clone().nth(1).is_some()
        && bindings.clone().all(|b| {
            b.original_identity
                .as_ref()
                .is_some_and(|id| !id.is_empty())
        });
    bindings.filter(move |b| !narrow || nominal_definition(b))
}

fn named_owner<'a>(
    model: &'a Model,
    caller: &'a Component,
    provider: &'a Component,
    facade: Option<&str>,
    bindings: &[Binding],
) -> Option<Permission<'a>> {
    let published = bindings.iter().filter(|b| {
        b.exposed
            && facade.is_none_or(|f| f == b.module)
            && owner_of(model, &b.module).and_then(|id| model.component_by_id(id)) == Some(provider)
            && published_path(provider, &b.module, Some(&b.name), false, true)
    });
    let mut candidates = nominal_candidates(model, published);
    let b = candidates.next()?;
    if candidates.next().is_some() {
        return None;
    }
    Some(permits_written(
        model,
        caller,
        provider,
        &b.module,
        Some(&b.name),
        false,
        true,
    ))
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
    if facade.is_some_and(|path| owner_of(model, path).is_none()) {
        return Permission::Checked(None);
    }
    // A facade with no binding for the returned owner leaves the defining module responsible.
    let route = facade
        .filter(|path| bindings.iter().any(|b| b.module == *path))
        .unwrap_or(module);
    let at_route = bindings.iter().filter(|b| b.module == route);
    let at_module = Permission::first(at_route.clone().map(allowed));
    if at_module.verdict() == Some(true) {
        // The compiler identified the module but did not select between aliases in it.
        let mut names = at_route.filter(|b| b.exposed).map(|b| &b.name);
        if let Some(first) = names.next() {
            if names.any(|name| name != first) {
                return Permission::Checked(None);
            }
        }
    }
    if facade.is_some() || at_module.verdict() == Some(true) {
        return at_module;
    }
    if at_module.verdict().is_none() {
        return Permission::Checked(None);
    }
    match Permission::first(bindings.iter().map(allowed)).verdict() {
        Some(true) => return Permission::UnprovenRoute,
        None => return Permission::Checked(None),
        Some(false) => {}
    }
    if bindings.is_empty() && !publishes_nothing(provider) && has_grants(caller) {
        Permission::Checked(None)
    } else {
        Permission::Checked(Some(false))
    }
}

#[cfg(test)]
#[path = "../tests/unit/requires_written_tests.rs"]
mod tests;
