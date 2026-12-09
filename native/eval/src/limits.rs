// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The profile limits of a contract and the layer metadata of `layer_order` (slice S4).
//!
//! Reference engine: `check/evaluation/rules.py` `profile_failures` with the table of
//! `ir/profiles.py`, `check/evaluation/crate_scope.py` `root_limits`, and `_layer_metadata_failures`
//! with `_layer_order_components`. The reference engine makes each limit a coverage failure: no
//! rule of the run passes.
//!
//! AD-644: a limit holds only what reads the part that it makes unknown. `rule_limit` gives the
//! limit that holds one rule: its own construct, kind or shape limit, or a symbol selector that it
//! reads (`symbol_reader`). `run_limits` gives the limits that hold the run and no rule: the
//! declarations that no rule reads and the symbol entries of the components. The scope proof
//! (`run.rs`, `Scope::hold_rule` and `Scope::hold_run`) turns a limit into a reason.
//!
//! The core reads no profile table and names no language. The linked collector states the
//! profile differences as typed data. Without those statements the run stays conservative:
//!
//! - `interface_boundary` is a limit of one profile only;
//! - a symbol-level selector is a limit unless the reply has the feature after which one profile
//!   reads such selectors.
//!
//! No profile has `crate_edges_only` today, so the crate scope limits of `root_limits` are empty.
//!
//! AD-500: a feature that the linked collector states as unsupported is not a limit of the run.
//! It holds only each rule that reads it: `symbol_reader` gives the symbol selector that a rule
//! reads, and `interface::receipt` refuses each `interface_boundary` rule without the feature.

use std::collections::HashSet;

use archkeel_contract::{Component, Contract, LayerOrder, Rule};
use archkeel_facts::envelope::{LimitSupport, ProfileLimits};

use crate::profiles::{component_evidence, component_in_evidence, target_in_profile_scope};
use crate::selection::layer_components;
use archkeel_model::{Graph, Model};

/// A part of the contract that a profile limit can hold back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Limit {
    /// A limit of every store-accepted profile: the subject that it names.
    Certain(String),
    /// A limit of some profiles only: the subject that it names.
    Unread(String),
}

/// The profile limits that hold the run and no rule (AD-644), in the order of
/// `profile_failures`: a symbol entry of a component (a rule that reads it is held by
/// `rule_limit`). No declaration is left that no rule reads (AD-3431).
pub(crate) fn run_limits(contract: &Contract, graph: &Graph) -> Vec<Limit> {
    let mut found = Vec::new();
    for component in contract.components() {
        let id = component.id().as_text();
        if has_symbol_public(component) || has_symbol_port(component, None) {
            found.extend(symbol_limit(graph, id));
        }
    }
    found
}

/// The profile limits that hold one rule: its own capability and any symbol capability it reads.
pub(crate) fn rule_limit(model: &Model, rule: &Rule) -> Vec<Limit> {
    let mut limits = Vec::new();
    for evidence in non_written_evidence(model, rule) {
        let mut found = own_limit(rule, evidence);
        found.extend(
            symbol_readers_for(model.contract(), rule, Some((model, evidence)))
                .into_iter()
                .filter_map(|subject| symbol_limit(evidence, &subject)),
        );
        for limit in found {
            if !limits.contains(&limit) {
                limits.push(limit);
            }
        }
    }
    limits
}

/// True when compiler `written_doors` supersede legacy syntax-collector gaps (`CoverageGaps`,
/// `ScopedGaps`, and `PairGaps`) for `rule` on `graph` (AD-2406, AD-2260 rule 5).
///
/// Layout rules (`CompleteAssignment`, `RootLayout`) do not require compiler facts when
/// `allow_build=false` (`Unavailability::NotConfigured`), so compiler facts supersede legacy
/// syntax gaps on them only when the compiler inventory actually ran and completed.
///
/// The match has no wildcard so every new rule kind must state whether `written_doors` replaces
/// syntax-level coverage for it.
pub(crate) fn written_doors_supersede_syntax(rule: &Rule, graph: &Graph) -> bool {
    let Some(doors) = graph.written_doors() else {
        return false;
    };
    match rule {
        Rule::CompleteRequires(_)
        | Rule::InterfaceBoundary(_)
        | Rule::ForbiddenDependency(_)
        | Rule::SiblingIsolation(_)
        | Rule::CompleteExternalScope(_)
        | Rule::ExternalDependencyScope(_)
        | Rule::NoComponentCycles(_) => true,
        Rule::CompleteAssignment(_) | Rule::RootLayout(_) => {
            doors.unavailable().is_none() && doors.complete()
        }
        Rule::UnusedPublic(_)
        | Rule::ForbiddenConstruct(_)
        | Rule::SignatureConformity(_)
        | Rule::FileSize(_)
        | Rule::LayerOrder(_) => false,
    }
}

/// The profiles of `rule_evidence` that rely on syntax-import `ProfileLimits` rather than
/// compiler `written_doors`. Used only for `ProfileLimits` capability checks (`rule_limit`,
/// `stated_holds`, and `interface_receipt`); observation state, scoped gaps, dynamic imports, and
/// scan receipts always read the full `rule_evidence`.
pub(crate) fn non_written_evidence<'g>(model: &'g Model, rule: &Rule) -> Vec<&'g Graph> {
    let evidence = rule_evidence(model, rule);
    if matches!(rule, Rule::CompleteRequires(_) | Rule::InterfaceBoundary(_)) {
        evidence
            .into_iter()
            .filter(|graph| graph.written_doors().is_none())
            .collect()
    } else {
        evidence
    }
}

/// The graph of each profile that the rule reads: the profiles of the modules in the rule's
/// subject scope, empty for contract-only or git-file-size rules, else every profile.
///
/// Never narrow `ExternalDependencyScope` to `allowed_sources` or `exact_sources`: unauthorized
/// dependencies outside them must still be detected across the complete subject scope.
pub(crate) fn rule_evidence<'g>(model: &'g Model, rule: &Rule) -> Vec<&'g Graph> {
    let graph = model.graph();
    match rule {
        Rule::FileSize(_) | Rule::LayerOrder(_) => Vec::new(),
        Rule::CompleteAssignment(rule) | Rule::CompleteExternalScope(rule) => {
            graph.evidence_under(rule.source().as_text())
        }
        Rule::ForbiddenConstruct(rule) => graph.evidence_under(rule.source().as_text()),
        Rule::UnusedPublic(rule) => graph.evidence_under(rule.source().as_text()),
        Rule::RootLayout(rule) => graph.evidence_under(rule.root().as_text()),
        Rule::SiblingIsolation(rule) => {
            evidence_under_all(graph, rule.members().iter().map(|member| member.as_text()))
        }
        Rule::ForbiddenDependency(rule) if !*rule.indirect() => {
            graph.evidence_under(rule.source().as_text())
        }
        Rule::NoComponentCycles(rule) => cycle_evidence(model, rule),
        Rule::SignatureConformity(_) => signature_evidence(model),
        Rule::ForbiddenDependency(_)
        | Rule::ExternalDependencyScope(_)
        | Rule::CompleteRequires(_)
        | Rule::InterfaceBoundary(_) => graph.evidence_all(),
    }
}

fn signature_evidence(model: &Model) -> Vec<&Graph> {
    let graph = model.graph();
    if !graph.is_mixed() {
        return vec![graph];
    }
    let declared = model.declared_signatures();
    if declared.is_empty() || declared.iter().any(|sig| sig.binding.is_none()) {
        return graph.evidence_all();
    }
    let prefixes = declared.iter().filter_map(|sig| {
        sig.binding
            .as_deref()
            .map(|binding| binding.split(':').next().unwrap_or(binding))
    });
    evidence_under_all(graph, prefixes)
}

fn cycle_evidence<'g>(
    model: &'g Model,
    rule: &archkeel_contract::NoComponentCycles,
) -> Vec<&'g Graph> {
    let graph = model.graph();
    let Some(labels) = rule.components() else {
        return graph.evidence_all();
    };
    if !graph.is_mixed() {
        return vec![graph];
    }
    let mut found: Vec<&'g Graph> = Vec::new();
    let mut matched = false;
    for (cid, component) in model.components().iter() {
        if !labels.contains(component.label()) {
            continue;
        }
        matched = true;
        if component.lifecycle() == &Some(archkeel_contract::Lifecycle::Planned)
            || !component_evidence(model, cid, component, &mut found)
        {
            return graph.evidence_all();
        }
    }
    if !matched || found.is_empty() {
        graph.evidence_all()
    } else {
        found
    }
}

fn evidence_under_all<'g, 'p>(
    graph: &'g Graph,
    prefixes: impl IntoIterator<Item = &'p str>,
) -> Vec<&'g Graph> {
    if !graph.is_mixed() {
        return vec![graph];
    }
    let mut found: Vec<&'g Graph> = Vec::new();
    let mut any = false;
    for prefix in prefixes {
        any = true;
        for evidence in graph.evidence_under(prefix) {
            if found.iter().all(|known| !std::ptr::eq(*known, evidence)) {
                found.push(evidence);
            }
        }
    }
    if !any || found.is_empty() {
        graph.evidence_all()
    } else {
        found
    }
}

/// A limit of a store-accepted profile for one rule. A stated unsupported feature is not a limit
/// of the run: `stated_holds` holds each rule that reads the selector (AD-500).
fn symbol_limit(graph: &Graph, subject: &str) -> Option<Limit> {
    match graph
        .observed()
        .profile_limits()
        .map(|limits| limits.dependency_symbols)
    {
        Some(LimitSupport::Supported | LimitSupport::Unsupported) => None,
        None if graph.observed().symbol_feature() => Some(Limit::Unread(subject.to_owned())),
        None => Some(Limit::Certain(subject.to_owned())),
    }
}

/// What the evaluation of one rule reads besides the module-level import edges (AD-500).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reads {
    /// The source constructs (`forbidden_construct`).
    Constructs,
    /// The `target_symbol` of the rule itself (`direction::forbidden`).
    OwnSymbol,
    /// The `through` ports of each component (`direction::crossings`).
    Ports,
    /// The module interface: the `public` entries of each component and the verdicts of each
    /// `target_symbol` rule (`interface::assess`, `interface::interface_crossings`).
    Interface,
    /// The public symbols of the modules and every import (`unused_public`, AD-670).
    Published,
    /// Only the module-level import edges.
    Edges,
}

/// What one rule reads. The match has no catch-all arm: a new rule kind does not compile until
/// it states what it reads, so it cannot forget a limit.
fn reads(rule: &Rule) -> Reads {
    match rule {
        Rule::InterfaceBoundary(_) => Reads::Interface,
        Rule::ForbiddenConstruct(_) => Reads::Constructs,
        Rule::ForbiddenDependency(rule) if rule.target_symbol().is_some() => Reads::OwnSymbol,
        Rule::CompleteRequires(_) => Reads::Ports,
        Rule::UnusedPublic(_) => Reads::Published,
        Rule::FileSize(_)
        | Rule::SignatureConformity(_)
        | Rule::ForbiddenDependency(_)
        | Rule::ExternalDependencyScope(_)
        | Rule::CompleteAssignment(_)
        | Rule::RootLayout(_)
        | Rule::CompleteExternalScope(_)
        | Rule::LayerOrder(_)
        | Rule::NoComponentCycles(_)
        | Rule::SiblingIsolation(_) => Reads::Edges,
    }
}

/// The limit of the part that only this rule reads (AD-644): its unexamined constructs, its
/// public symbols, or its interface. A symbol selector is read by more
/// rules (`symbol_reader`), so `rule_limit` gives it.
fn own_limit(rule: &Rule, graph: &Graph) -> Vec<Limit> {
    let id = archkeel_contract::head_of(rule).id().as_text().to_owned();
    match (reads(rule), rule) {
        (Reads::Interface, _) => match graph
            .observed()
            .profile_limits()
            .map(|limits| limits.interface_boundary)
        {
            // AD-500: `interface::receipt` refuses this rule alone without the feature.
            Some(LimitSupport::Supported | LimitSupport::Unsupported) => Vec::new(),
            None => vec![Limit::Unread(id)],
        },
        // The subject names what the collector lacks, so the row says why it is held.
        (Reads::Constructs, Rule::ForbiddenConstruct(rule)) => {
            let examined: HashSet<&str> = graph
                .observed()
                .construct_kinds()
                .iter()
                .map(String::as_str)
                .collect();
            let unexamined: Vec<String> = rule
                .constructs()
                .iter()
                .map(|kind| kind.word())
                .filter(|kind| !examined.contains(kind.as_str()))
                .collect();
            let mut limits = Vec::new();
            if !unexamined.is_empty() {
                let words = unexamined.join(", ");
                limits.push(Limit::Certain(format!(
                    "{id}: the collector examines no {words}"
                )));
            }
            if rule.selector().is_some() && !graph.observed().construct_selectors() {
                let lack = "the collector does not report a complete construct selector inventory";
                limits.push(Limit::Certain(format!("{id}: {lack}")));
            }
            limits
        }
        // AD-670: an absent symbol record may be an item that nobody uses, so a PASS needs every
        // public symbol; a violation that the model sees stays FAIL (AD-718).
        (Reads::Published, _) if !graph.observed().analysis().public_symbols => {
            vec![Limit::Certain(format!(
                "{id}: the collector does not state every public symbol"
            ))]
        }
        // No store-accepted profile limits these kinds (`profile_failures`); `rule_limit` gives
        // the limit of the own symbol of a `target_symbol` rule.
        (
            Reads::Constructs | Reads::OwnSymbol | Reads::Ports | Reads::Edges | Reads::Published,
            _,
        ) => Vec::new(),
    }
}

/// The subjects held when the linked collector cannot supply dependency symbols (AD-500).
pub(crate) fn stated_holds(model: &Model, rule: &Rule) -> Vec<String> {
    let mut held: Vec<String> = Vec::new();
    for evidence in non_written_evidence(model, rule) {
        let stated = evidence
            .observed()
            .profile_limits()
            .map_or_else(Vec::new, |stated| {
                stated_readers_for(model.contract(), rule, stated, Some((model, evidence)))
            });
        for subject in stated {
            if !held.contains(&subject) {
                held.push(subject);
            }
        }
    }
    held
}

fn rule_in_evidence(model: &Model, other: &Rule, evidence: &Graph) -> bool {
    !model.graph().is_mixed()
        || rule_evidence(model, other)
            .iter()
            .any(|graph| std::ptr::eq(*graph, evidence))
}

#[cfg(test)]
fn stated_readers(contract: &Contract, rule: &Rule, stated: ProfileLimits) -> Vec<String> {
    stated_readers_for(contract, rule, stated, None)
}

fn stated_readers_for(
    contract: &Contract,
    rule: &Rule,
    stated: ProfileLimits,
    scope: Option<(&Model, &Graph)>,
) -> Vec<String> {
    if stated.dependency_symbols != LimitSupport::Unsupported {
        return Vec::new();
    }
    // AD-749: a stated publication surface gives the interface rule each `public` symbol entry.
    if reads(rule) == Reads::Interface && stated.publication_surface == LimitSupport::Supported {
        return selectors_in(contract, scope).collect();
    }
    symbol_readers_for(contract, rule, scope)
}

#[cfg(test)]
fn symbol_readers(contract: &Contract, rule: &Rule) -> Vec<String> {
    symbol_readers_for(contract, rule, None)
}

fn symbol_readers_for(
    contract: &Contract,
    rule: &Rule,
    scope: Option<(&Model, &Graph)>,
) -> Vec<String> {
    match reads(rule) {
        Reads::OwnSymbol | Reads::Published => {
            vec![archkeel_contract::head_of(rule).id().as_text().to_owned()]
        }
        Reads::Ports => matching_symbol_components(contract, scope, true),
        Reads::Interface => {
            let mut found = matching_symbol_components(contract, scope, false);
            found.extend(selectors_in(contract, scope));
            found
        }
        Reads::Constructs | Reads::Edges => Vec::new(),
    }
}

fn matching_symbol_components(
    contract: &Contract,
    scope: Option<(&Model, &Graph)>,
    ports: bool,
) -> Vec<String> {
    contract
        .components()
        .iter()
        .filter(|c| {
            let wanted = if ports {
                has_symbol_port(c, scope)
            } else {
                has_symbol_public(c)
            };
            wanted && scope.is_none_or(|(m, ev)| component_in_evidence(m, c, ev))
        })
        .map(|c| c.id().as_text().to_owned())
        .collect()
}

fn has_symbol_public(component: &Component) -> bool {
    component
        .public()
        .iter()
        .flatten()
        .any(|e| e.as_text().contains(':'))
}

fn has_symbol_port(component: &Component, scope: Option<(&Model, &Graph)>) -> bool {
    component.requires().iter().flatten().any(|required| {
        required.effective_selectors().any(|e| e.contains(':'))
            && target_in_profile_scope(component, required.component().as_text(), scope)
    })
}

fn selectors_in<'a>(
    contract: &'a Contract,
    scope: Option<(&'a Model, &'a Graph)>,
) -> impl Iterator<Item = String> + 'a {
    contract
        .rules()
        .iter()
        .filter(move |other| {
            reads(other) == Reads::OwnSymbol
                && scope.is_none_or(|(m, ev)| rule_in_evidence(m, other, ev))
        })
        .map(|other| archkeel_contract::head_of(other).id().as_text().to_owned())
}

/// The components of a `layer_order` rule whose layer is absent or outside its order.
pub(crate) fn layer_gaps<'a>(contract: &'a Contract, rule: &LayerOrder) -> Vec<&'a Component> {
    layer_components(contract, rule)
        .into_iter()
        .filter(|c| {
            !c.layer()
                .as_ref()
                .is_some_and(|layer| rule.layers().contains(layer))
        })
        .collect()
}

#[cfg(test)]
#[path = "limits_tests.rs"]
mod tests;
