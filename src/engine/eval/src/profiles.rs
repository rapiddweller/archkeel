// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The evidence of a system of several profiles belongs to each profile (AD-3405). A rule reads the graph of the
//! profiles of the modules that it ranges over, never the union, which holds only the topology.

use archkeel_contract::{Component, Rule};
use archkeel_model::{Cause, ComponentId, Graph, Model, Reason};

/// True when `module` belongs to the profile of `evidence`. A graph of one profile holds every module.
pub(crate) fn in_profile(model: &Model, evidence: &Graph, module: &str) -> bool {
    !model.graph().is_mixed()
        || model.graph().profile_of(module) == Some(evidence.settings().profile_name())
}

fn push_graph<'g>(found: &mut Vec<&'g Graph>, evidence: &'g Graph) {
    if found.iter().all(|known| !std::ptr::eq(*known, evidence)) {
        found.push(evidence);
    }
}

/// Collect the profile graphs that hold modules owned or claimed by `component`.
pub(crate) fn component_evidence<'g>(
    model: &'g Model,
    cid: ComponentId,
    component: &Component,
    found: &mut Vec<&'g Graph>,
) -> bool {
    let graph = model.graph();
    let mut any = false;
    let owned_modules = graph
        .module_rows()
        .filter(|(mid, module)| {
            model.owner(*mid) == Some(cid) || archkeel_model::claims(component, module.name())
        })
        .filter_map(|(_, module)| graph.evidence_of(module.name()));
    for evidence in owned_modules {
        any = true;
        push_graph(found, evidence);
    }
    for exact in component.exact_modules() {
        any = true;
        for evidence in graph.evidence_under(exact.as_text()) {
            push_graph(found, evidence);
        }
    }
    any
}

/// Whether `component` owns modules in `evidence` in a mixed-profile graph.
/// Unobserved components stay conservative so a missing scan never yields a false PASS.
pub(crate) fn component_in_evidence(
    model: &Model,
    component: &Component,
    evidence: &Graph,
) -> bool {
    if !model.graph().is_mixed() {
        return true;
    }
    let Some((cid, _)) = model
        .component_entries()
        .find(|(_, item)| item.id() == component.id())
    else {
        return true;
    };
    let mut found = Vec::new();
    let matched = component_evidence(model, cid, component, &mut found);
    !matched || found.is_empty() || found.iter().any(|graph| std::ptr::eq(*graph, evidence))
}

/// Conservative check for mixed-profile symbol ports: returns `false` only when `target_label` is
/// proven to live exclusively in another language profile and `source` has zero observed crossings
/// to it inside `evidence`.
pub(crate) fn target_in_profile_scope(
    source: &Component,
    target_label: &str,
    scope: Option<(&Model, &Graph)>,
) -> bool {
    let Some((model, evidence)) = scope.filter(|(m, _)| m.graph().is_mixed()) else {
        return true;
    };
    let Some((id, target)) = model
        .component(target_label)
        .and_then(|id| Some((id, model.component_by_id(id)?)))
    else {
        return true;
    };
    let mut target_graphs = Vec::new();
    if !component_evidence(model, id, target, &mut target_graphs) || target_graphs.is_empty() {
        return true;
    }
    let source_profile = evidence.settings().profile_name();
    target_graphs
        .iter()
        .any(|graph| graph.settings().profile_name() == source_profile)
        || model.observed_crossings().any(|c| {
            c.source == source
                && c.target == target
                && in_profile(model, evidence, c.import.source_module())
        })
}

/// The hold of a rule whose two sides lie in different profiles.
pub(crate) fn cross_profile_hold(model: &Model, rule: &Rule) -> Option<Reason> {
    match rule {
        Rule::ForbiddenDependency(spec) => crosses_profiles(model, spec).then(|| {
            let id = archkeel_contract::head_of(rule).id().as_text().to_owned();
            Cause::CrossProfileEdge(id).into()
        }),
        // Only `forbidden_dependency` has this hold today.
        Rule::Limit(_)
        | Rule::ForbiddenConstruct(_)
        | Rule::ExternalDependencyScope(_)
        | Rule::CompleteAssignment(_)
        | Rule::RootLayout(_)
        | Rule::CompleteExternalScope(_)
        | Rule::CompleteRequires(_)
        | Rule::LayerOrder(_)
        | Rule::NoComponentCycles(_)
        | Rule::InterfaceBoundary(_)
        | Rule::SiblingIsolation(_)
        | Rule::UnusedPublic(_)
        | Rule::SignatureConformity(_) => None,
    }
}

/// True when the source and the target of a dependency rule lie in different profiles: only a declared edge joins
/// them, so the code cannot decide the rule.
pub(crate) fn crosses_profiles(
    model: &Model,
    rule: &archkeel_contract::ForbiddenDependency,
) -> bool {
    let graph = model.graph();
    let profiles = |side: &str| -> Vec<&str> {
        graph
            .evidence_under(side)
            .iter()
            .map(|evidence| evidence.settings().profile_name())
            .collect()
    };
    let (source, target) = (
        profiles(rule.source().as_text()),
        profiles(rule.target().as_text()),
    );
    graph.is_mixed() && source.iter().any(|from| target.iter().any(|to| from != to))
}
