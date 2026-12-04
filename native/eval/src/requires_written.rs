// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Requires decisions for compiler-written sites and their binding routes.

use std::collections::BTreeSet;

use archkeel_contract::Component;
use archkeel_facts::door::Binding;
use archkeel_model::{
    in_scope, owner_of, DoorInventory, Model, OwnedImport, WrittenCrossing, WrittenRoute,
};

use crate::crossing::Crossing;
use crate::interface_written::{published_path, publishes_nothing};
use crate::requires::{grant_covers, port_matches};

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
                .then(|| permits(source, target, module, name, prefix, exposed)),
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

fn permits(
    caller: &Component,
    provider: &Component,
    module: &str,
    name: Option<&str>,
    prefix: bool,
    exposed: bool,
) -> bool {
    let granted = |name: Option<&str>, prefix| {
        grant_covers(caller, provider, |port| {
            Some(match port.split_once(':') {
                Some((at, promised)) => {
                    at == module && (name == Some(promised) || prefix && name.is_none())
                }
                None => in_scope(module, port) && (name.is_none() || exposed),
            })
        }) == Some(true)
    };
    if published_path(provider, module, name, false, exposed) {
        return granted(name, prefix);
    }
    // At a prefix, a named publication and a narrow grant must cover the same name.
    prefix
        && name.is_none()
        && provider.public().iter().flatten().any(|entry| {
            let Some((at, published)) = entry.as_text().split_once(':') else {
                return false;
            };
            at == module
                && grant_covers(caller, provider, |port| {
                    port_matches(port, module, Some(published), true)
                }) == Some(true)
        })
}

fn implementation(
    caller: &Component,
    provider: &Component,
    module: &str,
    bindings: &[Binding],
) -> bool {
    permits(caller, provider, module, None, false, false)
        || bindings.iter().any(|binding| {
            binding.module == module
                && permits(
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
            permits(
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
        return Some(
            bindings
                .iter()
                .filter(|binding| binding.module == facade)
                .any(allowed),
        );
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
    if bindings.is_empty()
        && provider.public().iter().flatten().next().is_some()
        && caller.requires().iter().flatten().next().is_some()
    {
        None
    } else {
        Some(false)
    }
}
