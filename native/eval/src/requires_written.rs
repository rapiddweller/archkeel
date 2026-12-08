// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Requires decisions for compiler-written sites and their binding routes.

use std::collections::BTreeSet;

use archkeel_contract::Component;
use archkeel_facts::door::Binding;
use archkeel_model::{owner_of, DoorInventory, Model, OwnedImport, WrittenCrossing, WrittenRoute};

use crate::crossing::Crossing;
use crate::provider_door::publishes_nothing;
use crate::requires::{has_grants, permits_written};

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
                .then(|| permits_written(source, target, module, name, prefix, exposed)),
            None,
        ),
        WrittenRoute::Implementation(bindings) => (
            Some(implementation(
                source,
                target,
                import.target_module(),
                bindings,
            )),
            None,
        ),
        WrittenRoute::Operation {
            facade,
            bindings,
            through_impl,
        } => (
            if through_impl
                && facade.is_none()
                && implementation(source, target, import.target_module(), bindings)
            {
                Some(true)
            } else {
                operation(
                    model,
                    source,
                    target,
                    import.target_module(),
                    facade,
                    bindings,
                )
            },
            None,
        ),
        WrittenRoute::Unresolved(cause) => (None, Some(cause)),
    };
    Some(Crossing {
        import,
        source,
        target,
        permission,
        written_cause,
    })
}

fn implementation(
    caller: &Component,
    provider: &Component,
    module: &str,
    bindings: &[Binding],
) -> bool {
    permits_written(caller, provider, module, None, false, false)
        || bindings.iter().any(|binding| {
            binding.module == module
                && permits_written(
                    caller,
                    provider,
                    module,
                    Some(&binding.name),
                    false,
                    binding.exposed,
                )
        })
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
        let publisher =
            owner_of(model.components(), &binding.module).and_then(|id| model.component_by_id(id));
        publisher.is_some_and(|publisher| {
            permits_written(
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
        owner_of(model.components(), facade)?;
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
        return Some(bindings.iter().filter(wanted).any(allowed));
    }
    if bindings
        .iter()
        .filter(|binding| binding.module == module)
        .any(allowed)
    {
        return Some(true);
    }
    if bindings.iter().any(allowed) {
        return None;
    }
    if bindings.is_empty() && !publishes_nothing(provider) && has_grants(caller) {
        None
    } else {
        Some(false)
    }
}
