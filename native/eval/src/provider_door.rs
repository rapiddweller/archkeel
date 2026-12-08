// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The import scope of `interface_boundary` (AD-428). Lifecycle checks are separate.
//! Each selected crossing needs a known binding and evidence for the entry that it uses.

use archkeel_contract::{Component, InterfaceBoundary};
use archkeel_facts::envelope::LimitSupport;

use archkeel_model::{owner_of, Graph, HeldImport, Import, InterfaceGap, Model, OwnedImport};

use crate::crossing::{Crossing, Publication};

/// An absent or empty `public` list publishes nothing (AD-2260 rule 4).
pub(super) fn publishes_nothing(component: &Component) -> bool {
    component.public().iter().flatten().next().is_none()
}

/// The names a provider explicitly lists at a module.
pub(super) fn published_names<'a>(
    provider: &'a Component,
    module: &'a str,
) -> impl Iterator<Item = &'a str> {
    provider.public().iter().flatten().filter_map(move |entry| {
        let (at, name) = entry.as_text().split_once(':')?;
        (at == module).then_some(name)
    })
}

/// Decide whether the provider publishes the path with the given binding evidence.
pub(super) fn published_path(
    provider: &Component,
    module: &str,
    name: Option<&str>,
    prefix: bool,
    exposed: bool,
) -> bool {
    ((name.is_none() || exposed)
        && provider
            .public()
            .iter()
            .flatten()
            .any(|entry| entry.as_text() == module))
        || published_names(provider, module)
            .any(|published| name == Some(published) || prefix && name.is_none())
}

/// Crossings and their relation to the target component's published names.
pub(crate) fn interface_crossings<'m>(
    model: &'m Model,
    rule: &InterfaceBoundary,
) -> Vec<Crossing<'m>> {
    model
        .graph()
        .evidence_all()
        .into_iter()
        .flat_map(|evidence| profile_crossings(model, rule, evidence))
        .collect()
}

/// The crossings of the modules of ONE profile, from the evidence of that profile.
fn profile_crossings<'m>(
    model: &'m Model,
    rule: &InterfaceBoundary,
    evidence: &'m Graph,
) -> Vec<Crossing<'m>> {
    if let Some(doors) = evidence.written_doors() {
        return crate::interface_written::crossings(model, doors);
    }
    if evidence.observed().analysis().written_sites_required {
        return Vec::new();
    }
    model
        .observed_crossings()
        .filter_map(
            |OwnedImport {
                 import,
                 source,
                 target,
             }| {
                if !crate::profiles::in_profile(model, evidence, import.source_module()) {
                    return None;
                }
                if import.selected_impl()
                    || (import.under_type_checking() && !rule.include_type_checking())
                    || namespace(model, import)
                {
                    return None;
                }
                Some(Crossing {
                    import,
                    source,
                    target,
                    permission: import_publication(
                        model,
                        target,
                        import,
                        module_object_granted(rule, import),
                    )
                    .ok(),
                    written_cause: None,
                })
            },
        )
        .collect()
}

/// AD-604: an import of a whole module binds no name when the collector writes each use through
/// it as a record of its own. The uses are the crossings; the import itself publishes nothing.
fn namespace(model: &Model, import: &Import) -> bool {
    import.written_binding().is_none()
        && import.symbols_known()
        && import.symbol().is_none()
        && model
            .graph()
            .analysis_of(import.source_module())
            .is_some_and(|analysis| analysis.namespace_uses)
}

/// AD-608: a re-export that publishes a name outside its package must publish a name that its
/// component lists in `public` (`module:name`, or the whole module). A component without
/// `public` is no subject, as for an import.
pub(crate) fn interface_publications<'m>(
    model: &'m Model,
    rule: &InterfaceBoundary,
) -> Vec<Publication<'m>> {
    model
        .graph()
        .evidence_all()
        .into_iter()
        .flat_map(|evidence| profile_publications(model, rule, evidence))
        .collect()
}

/// The publications of the modules of ONE profile, from the evidence of that profile.
fn profile_publications<'m>(
    model: &'m Model,
    rule: &InterfaceBoundary,
    evidence: &'m Graph,
) -> Vec<Publication<'m>> {
    if let Some(doors) = evidence.written_doors() {
        return doors
            .publications(model)
            .filter_map(|(import, component, name)| publication(import, component, name, true))
            .collect();
    }
    if evidence.observed().analysis().written_sites_required {
        return Vec::new();
    }
    let components = model.components();
    model
        .graph()
        .imports()
        .iter()
        .filter_map(|import| {
            let name = import.published_as()?;
            if !crate::profiles::in_profile(model, evidence, import.source_module())
                || !model.selects(import.source_module())
                || (import.under_type_checking() && !rule.include_type_checking())
            {
                return None;
            }
            let component = components.get(owner_of(components, import.source_module())?)?;
            publication(import, component, name, name != "*")
        })
        .collect()
}

fn publication<'m>(
    import: &'m Import,
    component: &'m Component,
    name: &'m str,
    name_known: bool,
) -> Option<Publication<'m>> {
    component.public().as_ref()?;
    let listed = published_path(component, import.source_module(), Some(name), false, true);
    Some(Publication {
        import,
        component,
        name,
        listed,
        name_known,
    })
}

/// Imports and publications whose binding evidence does not establish a public relation.
pub(crate) fn unresolved_publications(model: &Model, rule: &InterfaceBoundary) -> Vec<HeldImport> {
    let mut undecided: Vec<(InterfaceGap, &Import, Option<&str>)> = Vec::new();
    for crossing in interface_crossings(model, rule) {
        if let Err(gap) = import_publication(
            model,
            crossing.target,
            crossing.import,
            module_object_granted(rule, crossing.import),
        ) {
            undecided.push((gap, crossing.import, crossing.import.symbol()));
        }
    }
    for publication in interface_publications(model, rule) {
        // A re-export that is also a crossing is one import: the crossing names it first.
        let counted = undecided
            .iter()
            .any(|(_, seen, _)| seen.id() == publication.import.id());
        if !publication.listed && !publication.name_known && !counted {
            let gap = InterfaceGap::UnreadBinding;
            undecided.push((gap, publication.import, Some(publication.name)));
        }
    }
    undecided
        .into_iter()
        .map(|(gap, import, name)| import.held_binding(gap, name))
        .collect()
}

/// The relation between an observed import and the provider's published names.
pub(crate) fn import_publication(
    model: &Model,
    target: &Component,
    import: &Import,
    module_object: bool,
) -> Result<bool, InterfaceGap> {
    if publishes_nothing(target) {
        return Ok(false);
    }
    if let Some(resolved) = import.written_binding() {
        return python_written_entry(target, import, resolved, module_object);
    }
    if import.under_type_checking()
        && (!import.symbols_known()
            || import.symbol().is_none_or(|n| n == "*" || n == "default")
            || !(1..=2).contains(&import.reexport_chain().len()))
    {
        return Err(InterfaceGap::TypePublication);
    }
    let module = import.target_module();
    if import.declared() {
        return declared_module(target, module);
    }
    if !import.symbols_known()
        && import.symbol().is_none()
        && (import.module_namespace() || surface_stated(model, import.source_module()))
    {
        return match declared_module(target, module) {
            Ok(false) if !import.route_complete() => Err(InterfaceGap::PublicationRoute),
            decision => decision,
        };
    }
    if !import.symbols_known() || import.symbol() == Some("*") {
        return Err(InterfaceGap::UnreadBinding);
    }
    let Some(name) = import.symbol() else {
        return Ok(published_path(target, module, None, false, false) || module_object);
    };
    if name.starts_with('_') {
        return Ok(false);
    }
    let route = format!("{module}.{name}");
    if !import.reexport_chain().contains(&route) {
        return Err(InterfaceGap::PublicationRoute);
    }
    // 4.0.1 `interface_covers_import`: the import is public when any hop of its route is. A
    // named type route keeps its first hop only (the collector proves one or two hops).
    let chain = import.reexport_chain();
    let hops = if import.under_type_checking() {
        &chain[..1.min(chain.len())]
    } else {
        chain
    };
    let mut unread = None;
    for hop in hops {
        let Some((hop_module, hop_name)) = hop.rsplit_once('.') else {
            continue;
        };
        match covers_port(model, target, hop_module, hop_name) {
            Ok(true) => return Ok(true),
            Ok(false) => {}
            Err(gap) => unread = Some(gap),
        }
    }
    match unread {
        Some(gap) => Err(gap),
        // AD-604: a later hop of a route that the collector proves only in part may be public.
        None if !import.route_complete() => Err(InterfaceGap::PublicationRoute),
        None => Ok(false),
    }
}

fn python_written_entry(
    provider: &Component,
    import: &Import,
    resolved: bool,
    module_object: bool,
) -> Result<bool, InterfaceGap> {
    if !resolved {
        return Err(InterfaceGap::UnreadBinding);
    }
    let module = import.target_module();
    let name = import.symbol();
    if name.is_some_and(|name| name.starts_with('_')) {
        return Ok(false);
    }
    let exposure = import.written_exposure();
    if published_path(
        provider,
        module,
        name,
        name.is_none() && !import.call_form(),
        exposure == Some(true),
    ) || name.is_none() && module_object
    {
        return Ok(true);
    }
    if name.is_some() && exposure.is_none() && published_path(provider, module, None, false, false)
    {
        return Err(InterfaceGap::PublicationSurface);
    }
    Ok(false)
}

fn module_object_granted(rule: &InterfaceBoundary, import: &Import) -> bool {
    rule.module_object_grants().iter().flatten().any(|grant| {
        grant.source_module().as_text() == import.source_module()
            && grant.target_module().as_text() == import.target_module()
    })
}

/// AD-1601: a module that a declared `loads` list names binds no known name; its owner decides it
/// on the module. It passes when `public` lists the module, and it is a gap when `public` lists
/// only names of it. Otherwise no name of it is public: the import fails, as for a loaded module
/// that is not below the interface.
fn declared_module(provider: &Component, module: &str) -> Result<bool, InterfaceGap> {
    if published_path(provider, module, None, false, false) {
        Ok(true)
    } else if published_names(provider, module).next().is_some() {
        Err(InterfaceGap::UnreadBinding)
    } else {
        Ok(false)
    }
}

/// True when the linked collector states the publication surface of each import (AD-749).
fn surface_stated(model: &Model, module: &str) -> bool {
    model
        .graph()
        .evidence_of(module)
        .and_then(|evidence| evidence.observed().profile_limits())
        .is_some_and(|p| p.publication_surface == LimitSupport::Supported)
}

/// `facade_covers`: one hop of a route against the public entries of the target component.
pub(super) fn covers_port(
    model: &Model,
    target: &Component,
    module: &str,
    name: &str,
) -> Result<bool, InterfaceGap> {
    if name.starts_with('_') {
        return Ok(false);
    }
    if published_path(target, module, Some(name), false, false) {
        return Ok(true);
    }
    if !published_path(target, module, None, false, false) {
        return Ok(false);
    }
    let file = model
        .graph()
        .modules()
        .iter()
        .find(|(_, m)| m.name() == module)
        .map(|(_, m)| m);
    file.map(|m| {
        m.exports().is_empty() && !m.exports_literal() || m.exports().iter().any(|n| n == name)
    })
    .ok_or(InterfaceGap::PublicationSurface)
}

/// `interface_covers_import` for a count of uses (AD-514): whether the route of an import reaches
/// a public entry of `target`. A hop that the survey cannot read counts as not reaching it, so a
/// caller that counts uses never counts one that it cannot prove.
pub(super) fn publishes(
    model: &Model,
    target: &Component,
    module: &str,
    symbol: Option<&str>,
    hops: &[String],
) -> bool {
    let Some(name) = symbol else {
        return published_path(target, module, None, false, false);
    };
    if publishes_nothing(target) || name.starts_with('_') {
        return false;
    }
    hops.iter().any(|hop| {
        hop.rsplit_once('.').is_some_and(|(hop_module, hop_name)| {
            covers_port(model, target, hop_module, hop_name) == Ok(true)
        })
    })
}
