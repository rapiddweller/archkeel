// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The import scope of `interface_boundary` (AD-428). Lifecycle checks are separate.
//! Each selected crossing needs a known binding and evidence for the entry that it uses.

use std::collections::HashSet;

use archkeel_contract::{Component, InterfaceBoundary, Rule};
use archkeel_facts::envelope::LimitSupport;

use crate::causes::{InterfaceGap, InterfaceHold};
use crate::direction_types::{Crossing, Judged, Publication};
use crate::imports::Import;
use crate::model::Model;
use crate::ownership::owner_of;
use crate::reason::Reason;
use archkeel_facts::vocab::RouteWithheld;

/// One judgement serves both violations and the existing scope proof.
pub fn interface_crossings<'m>(model: &'m Model, rule: &InterfaceBoundary) -> Vec<Crossing<'m>> {
    if let Some(doors) = model.graph().written_doors() {
        return doors.crossings(model, crate::written_doors::Policy::Interface);
    }
    let rejected: HashSet<&str> = model
        .contract()
        .rules()
        .iter()
        .filter_map(|r| match r {
            Rule::ForbiddenDependency(r) => Some(crate::direction::forbidden(model, r)),
            _ => None,
        })
        .flatten()
        .filter(|(_, j)| *j == Judged::Fail)
        .map(|(i, _)| i.id())
        .collect();
    model
        .graph()
        .imports()
        .iter()
        .filter_map(|import| {
            if !model.selects(import.source_module())
                || rejected.contains(import.id())
                || import.selected_impl()
                || (import.under_type_checking() && !rule.include_type_checking())
                || namespace(model, import)
            {
                return None;
            }
            let components = model.components();
            let from = owner_of(components, import.source_module())?;
            let to = owner_of(components, import.target_module())?;
            let source = components.get(from)?;
            let target = components.get(to)?;
            if from == to || target.public().is_none() {
                return None;
            }
            let judged = match assess(model, rule, target, import) {
                Ok(true) => Judged::Pass,
                Ok(false) => Judged::Fail,
                Err(_) => Judged::Undecided,
            };
            Some(Crossing {
                import,
                source,
                target,
                judged,
            })
        })
        .collect()
}

/// AD-604: an import of a whole module binds no name when the collector writes each use through
/// it as a record of its own. The uses are the crossings; the import itself publishes nothing.
fn namespace(model: &Model, import: &Import) -> bool {
    import.published.written_binding.is_none()
        && import.symbols_known()
        && import.symbol().is_none()
        && model.graph().observed().analysis.namespace_uses
}

/// AD-608: a re-export that publishes a name outside its package must publish a name that its
/// component lists in `public` (`module:name`, or the whole module). A component without
/// `public` is no subject, as for an import.
pub fn interface_publications<'m>(
    model: &'m Model,
    rule: &InterfaceBoundary,
) -> Vec<Publication<'m>> {
    if let Some(doors) = model.graph().written_doors() {
        return doors.publications(model);
    }
    let components = model.components();
    model
        .graph()
        .imports()
        .iter()
        .filter_map(|import| {
            let name = import.published_as()?;
            if !model.selects(import.source_module())
                || (import.under_type_checking() && !rule.include_type_checking())
            {
                return None;
            }
            let component = components.get(owner_of(components, import.source_module())?)?;
            let public = component.public().as_ref()?;
            let module = import.source_module();
            let listed = public.iter().any(|entry| {
                let entry = entry.as_text();
                entry == module || entry == format!("{module}:{name}")
            });
            let judged = match (name, listed) {
                (_, true) => Judged::Pass,
                ("*", false) => Judged::Undecided,
                (_, false) => Judged::Fail,
            };
            Some(Publication {
                import,
                component,
                name,
                judged,
            })
        })
        .collect()
}

/// A receipt never creates a PASS. `Scope::complete` consumes it with all other proofs.
pub(crate) fn receipt(model: &Model, rule: &InterfaceBoundary) -> Result<(), Reason> {
    let supported = model
        .graph()
        .observed()
        .profile_limits
        .is_some_and(|p| p.interface_boundary == LimitSupport::Supported);
    if !supported {
        return Err(Reason::Interface(InterfaceHold::bare(
            InterfaceGap::PublicationSurface,
        )));
    }
    let mut undecided: Vec<(InterfaceGap, &Import, Option<&str>)> = Vec::new();
    for crossing in interface_crossings(model, rule) {
        if let Err(gap) = assess(model, rule, crossing.target, crossing.import) {
            undecided.push((gap, crossing.import, crossing.import.symbol()));
        }
    }
    for publication in interface_publications(model, rule) {
        // A re-export that is also a crossing is one import: the crossing names it first.
        let counted = undecided
            .iter()
            .any(|(_, seen, _)| seen.id() == publication.import.id());
        if publication.judged == Judged::Undecided && !counted {
            let gap = InterfaceGap::UnreadBinding;
            undecided.push((gap, publication.import, Some(publication.name)));
        }
    }
    let listed = undecided
        .iter()
        .map(|(gap, import, name)| crate::direction::held_import(import, *gap, *name));
    if let Some(hold) = InterfaceHold::of(listed) {
        return Err(Reason::Interface(hold));
    }
    if model
        .graph()
        .modules()
        .iter()
        .any(|(id, _)| model.holds(id))
    {
        Ok(())
    } else {
        Err(Reason::NoSubjects)
    }
}

fn assess(
    model: &Model,
    rule: &InterfaceBoundary,
    target: &Component,
    import: &Import,
) -> Result<bool, InterfaceGap> {
    if let Some(resolved) = import.published.written_binding {
        return python_written_entry(rule, target, import, resolved);
    }
    if import.under_type_checking()
        && (!import.symbols_known()
            || import.symbol().is_none_or(|n| n == "*" || n == "default")
            || !(1..=2).contains(&import.reexport_chain().len()))
    {
        return Err(InterfaceGap::TypePublication);
    }
    let public: Vec<&str> = target
        .public()
        .iter()
        .flatten()
        .map(|p| p.as_text())
        .collect();
    let module = import.target_module();
    if import.declared() {
        return declared_module(&public, module);
    }
    if !import.symbols_known()
        && import.symbol().is_none()
        && (import.module_namespace() || surface_stated(model))
    {
        return whole_namespace(&public, module, import);
    }
    if !import.symbols_known() || import.symbol() == Some("*") {
        return Err(InterfaceGap::UnreadBinding);
    }
    let Some(name) = import.symbol() else {
        return Ok(public.contains(&module) || module_object_granted(rule, import));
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
        match covers(model, &public, hop_module, hop_name) {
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

/// The entry at the source token, before following a re-export or executing it.
pub(crate) struct WrittenEntry<'a> {
    pub(crate) module: &'a str,
    pub(crate) name: Option<&'a str>,
    pub(crate) prefix: bool,
    pub(crate) exposed: bool,
}

pub(crate) fn written_entry_public(provider: &Component, site: WrittenEntry<'_>) -> bool {
    provider
        .public()
        .iter()
        .flatten()
        .any(|entry| match entry.as_text().split_once(':') {
            Some((module, name)) => {
                module == site.module
                    && (site.name == Some(name) || site.prefix && site.name.is_none())
            }
            None => entry.as_text() == site.module && (site.name.is_none() || site.exposed),
        })
}

fn python_written_entry(
    rule: &InterfaceBoundary,
    provider: &Component,
    import: &Import,
    resolved: bool,
) -> Result<bool, InterfaceGap> {
    if !resolved {
        return Err(InterfaceGap::UnreadBinding);
    }
    let module = import.target_module();
    let name = import.symbol();
    if name.is_some_and(|name| name.starts_with('_')) {
        return Ok(false);
    }
    let exposure = import.published.written_exposure;
    let site = WrittenEntry {
        module,
        name,
        prefix: name.is_none() && !import.call_form(),
        exposed: exposure == Some(true),
    };
    if written_entry_public(provider, site) || name.is_none() && module_object_granted(rule, import)
    {
        return Ok(true);
    }
    if name.is_some()
        && exposure.is_none()
        && provider
            .public()
            .iter()
            .flatten()
            .any(|entry| entry.as_text() == module)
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
fn declared_module(public: &[&str], module: &str) -> Result<bool, InterfaceGap> {
    let prefix = format!("{module}:");
    if public.contains(&module) {
        Ok(true)
    } else if public.iter().any(|entry| entry.starts_with(&prefix)) {
        Err(InterfaceGap::UnreadBinding)
    } else {
        Ok(false)
    }
}

/// True when the linked collector states the publication surface of each import (AD-749).
fn surface_stated(model: &Model) -> bool {
    model
        .graph()
        .observed()
        .profile_limits
        .is_some_and(|p| p.publication_surface == LimitSupport::Supported)
}

/// A TypeScript import call gives a module namespace. A profile with a stated publication surface
/// (AD-749) can also give a whole-module import. Without evidence of named uses, it passes when `public`
/// lists the module. It fails only when no name of the module can be public: no `module:name`
/// entry, and a complete route, so no re-export of the module can pass on a name of another
/// module. Any other case is a gap.
fn whole_namespace(public: &[&str], module: &str, import: &Import) -> Result<bool, InterfaceGap> {
    let prefix = format!("{module}:");
    if public.contains(&module) {
        Ok(true)
    } else if public.iter().any(|entry| entry.starts_with(&prefix)) {
        Err(InterfaceGap::UnreadBinding)
    } else if !import.route_complete() {
        Err(InterfaceGap::PublicationRoute)
    } else {
        Ok(false)
    }
}

/// `facade_covers`: one hop of a route against the public entries of the target component.
fn covers(model: &Model, public: &[&str], module: &str, name: &str) -> Result<bool, InterfaceGap> {
    if name.starts_with('_') {
        return Ok(false);
    }
    if public.contains(&format!("{module}:{name}").as_str()) {
        return Ok(true);
    }
    if !public.contains(&module) {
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
pub fn publishes(
    model: &Model,
    target: &Component,
    module: &str,
    symbol: Option<&str>,
    hops: &[String],
) -> bool {
    let public: Vec<&str> = target
        .public()
        .iter()
        .flatten()
        .map(|p| p.as_text())
        .collect();
    let Some(name) = symbol else {
        return public.contains(&module);
    };
    if target.public().is_none() || name.starts_with('_') {
        return false;
    }
    hops.iter().any(|hop| {
        hop.rsplit_once('.').is_some_and(|(hop_module, hop_name)| {
            covers(model, &public, hop_module, hop_name) == Ok(true)
        })
    })
}

/// The hops of the route that the collector could not prove (#2203), through each re-export under
/// its public name: the held route may reach each of them.
pub fn withheld_hops(import: &Import) -> &[String] {
    import.route_withheld().1
}

/// The word of the cause that the collector states for the withheld route of an import
/// (AD-1210), and the module or hop that it names, when it names one (#2089).
pub fn withheld_cause(import: &Import) -> Option<(&'static str, Option<&str>)> {
    let (cause, at) = import.route_withheld().0?;
    Some((cause.as_str(), at.as_deref()))
}

/// The word of the cause and the place that it names, when an import states a cause that comes
/// from a module with an opaque surface (`unread_all`, `outside_write` and each escape): the
/// survey writes no symbol record for such a module (#2089). The import names its own module;
/// the cause may sit on a module of the route.
pub(crate) fn opaque_surface(import: &Import) -> Option<&(RouteWithheld, Option<String>)> {
    use archkeel_facts::vocab::RouteWithheld::{
        AmbiguousReexport, TypeCheckingReexport, UncertainHop,
    };
    let withheld = import.route_withheld().0?;
    match withheld.0 {
        AmbiguousReexport | UncertainHop | TypeCheckingReexport => None,
        _ => Some(withheld),
    }
}
