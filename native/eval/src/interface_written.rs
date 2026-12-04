// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The provider's publication decision for compiler-written bindings.

use std::collections::BTreeSet;

use archkeel_contract::Component;
use archkeel_facts::door::Binding;
use archkeel_model::{owner_of, DoorInventory, Model, OwnedImport, WrittenCrossing, WrittenRoute};

use crate::crossing::Crossing;

pub(super) fn crossings<'m>(model: &'m Model, doors: &'m DoorInventory) -> Vec<Crossing<'m>> {
    let mut seen = BTreeSet::new();
    doors
        .owned_sites(model)
        .filter_map(|site| interface_crossing(model, site))
        .filter(|site| seen.insert((site.import.id(), site.permission, site.written_cause)))
        .collect()
}

fn interface_crossing<'m>(model: &Model, site: WrittenCrossing<'m>) -> Option<Crossing<'m>> {
    let OwnedImport {
        import,
        source,
        target,
    } = site.owned;
    if source == target
        && !matches!(
            site.route,
            WrittenRoute::Unresolved(_)
                | WrittenRoute::Operation {
                    through_impl: true,
                    ..
                }
        )
    {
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
                .then(|| published_path(target, module, name, prefix, exposed)),
            None,
        ),
        WrittenRoute::Implementation(bindings) => (
            Some(
                published_path(target, import.target_module(), None, false, false)
                    || bindings.iter().any(|bind| {
                        bind.module == import.target_module()
                            && published_path(
                                target,
                                &bind.module,
                                Some(&bind.name),
                                false,
                                bind.exposed,
                            )
                    }),
            ),
            None,
        ),
        WrittenRoute::Operation {
            facade,
            bindings,
            through_impl,
        } => (
            Some(
                !publishes_nothing(target)
                    && published_operation(model, target, facade, bindings, through_impl),
            ),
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

fn published_operation(
    model: &Model,
    provider: &Component,
    facade: Option<&str>,
    bindings: &[Binding],
    through_impl: bool,
) -> bool {
    bindings.iter().any(|binding| {
        let publisher =
            owner_of(model.components(), &binding.module).and_then(|id| model.component_by_id(id));
        publisher.is_some_and(|publisher| {
            (publisher == provider || facade == Some(&binding.module) || through_impl)
                && published_path(
                    publisher,
                    &binding.module,
                    Some(&binding.name),
                    false,
                    binding.exposed,
                )
        })
    })
}

/// An absent or empty `public` list publishes nothing (AD-2260 rule 4).
pub(super) fn publishes_nothing(component: &Component) -> bool {
    component.public().iter().flatten().next().is_none()
}

pub(crate) fn published_path(
    provider: &Component,
    module: &str,
    name: Option<&str>,
    prefix: bool,
    exposed: bool,
) -> bool {
    provider
        .public()
        .iter()
        .flatten()
        .any(|entry| match entry.as_text().split_once(':') {
            Some((at, promised)) => {
                at == module && (name == Some(promised) || prefix && name.is_none())
            }
            None => module == entry.as_text() && (name.is_none() || exposed),
        })
}
