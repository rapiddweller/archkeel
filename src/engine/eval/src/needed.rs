// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The scan evidence that the semantics of each rule kind need (`receipts::coverage` checks it).

use archkeel_contract::{Rule, RuleKind, SelectorMatch, TargetKind};
use archkeel_model::Authority;

/// True when the rule can use direct module imports without names or transitive paths.
pub fn reads_direct_module_imports(rule: &Rule) -> bool {
    matches!(rule, Rule::ForbiddenDependency(spec)
        if !*spec.indirect() && *spec.target_kind() == TargetKind::Module
            && spec.target_symbol().is_none())
}

/// True when a rule of this kind can decide from the written imports, without compiler facts (AD-4107).
pub fn decides_from_written_imports(kind: RuleKind) -> bool {
    match kind {
        RuleKind::CompleteExternalScope
        | RuleKind::ExternalDependencyScope
        | RuleKind::ForbiddenDependency => true,
        RuleKind::CompleteAssignment
        | RuleKind::CompleteRequires
        | RuleKind::ForbiddenConstruct
        | RuleKind::InterfaceBoundary
        | RuleKind::LayerOrder
        | RuleKind::Limit
        | RuleKind::NoComponentCycles
        | RuleKind::RootLayout
        | RuleKind::SiblingIsolation
        | RuleKind::SignatureConformity
        | RuleKind::UnusedPublic => false,
    }
}

/// Contract types enter grants, signatures and the provider's public surface (AD-3930).
/// Only rules select their evidence. `Subject::Run` always keeps both module and type binding holds.
pub(crate) fn reads_type_bindings(kind: RuleKind) -> bool {
    match kind {
        RuleKind::CompleteRequires
        | RuleKind::SignatureConformity
        | RuleKind::InterfaceBoundary
        | RuleKind::UnusedPublic => true,
        RuleKind::CompleteAssignment
        | RuleKind::CompleteExternalScope
        | RuleKind::ExternalDependencyScope
        | RuleKind::Limit
        | RuleKind::ForbiddenConstruct
        | RuleKind::ForbiddenDependency
        | RuleKind::LayerOrder
        | RuleKind::NoComponentCycles
        | RuleKind::RootLayout
        | RuleKind::SiblingIsolation => false,
    }
}

/// The scan evidence that the semantics of a rule kind need. `Whole` is every component domain: the rule can be
/// broken by a module of any component (an importer, a cycle member, a user). `Under` is exact when the rule judges
/// only the modules under its own package prefixes: the components that claim such a module must be inside the roots,
/// and the others cannot change the verdict. A prefix that no component claims needs every component.
pub(crate) enum Needed<'a> {
    Whole,
    Under(Vec<&'a str>),
}

/// The scan evidence that a rule kind needs beyond its own receipt; `None` when the kind has no common need. The match
/// has no wildcard on purpose: a new rule kind does not compile until its evidence is stated here.
pub(crate) fn needed(rule: &Rule) -> Option<Needed<'_>> {
    use Needed::{Under, Whole};
    match rule {
        // These three carry their check in their own receipt (`receipts::{cycle, requires, interface}`): a cycle
        // can close through any component, and each import must be a declared requirement.
        Rule::NoComponentCycles(_) | Rule::CompleteRequires(_) | Rule::InterfaceBoundary(_) => None,
        // The files are listed and measured by Git for its own globs: no scan root decides its evidence.
        Rule::Limit(_) | Rule::SignatureConformity(_) => None,
        // The rule judges the modules under one package: a component elsewhere cannot change its verdict.
        Rule::CompleteAssignment(rule) | Rule::CompleteExternalScope(rule) => {
            Some(Under(vec![rule.source().as_text()]))
        }
        Rule::RootLayout(rule) => Some(Under(vec![rule.root().as_text()])),
        Rule::SiblingIsolation(rule) => Some(Under(
            rule.members()
                .iter()
                .map(|member| member.as_text())
                .collect(),
        )),
        Rule::ForbiddenDependency(rule)
            if !*rule.indirect()
                && *rule.source_match() == SelectorMatch::Prefix
                && *rule.target_match() == SelectorMatch::Prefix
                && *rule.target_kind() == TargetKind::Module =>
        {
            Some(Under(vec![
                rule.source().as_text(),
                rule.target().as_text(),
            ]))
        }
        // An importer, a user, an edge of a layer or a receiver can be in any component. `forbidden_construct` could
        // be narrowed to its source like the kinds above, but no fixture with a language that states constructs proves
        // it yet, so it keeps the whole contract.
        Rule::ExternalDependencyScope(_)
        | Rule::LayerOrder(_)
        | Rule::UnusedPublic(_)
        | Rule::ForbiddenConstruct(_)
        | Rule::ForbiddenDependency(_) => Some(Whole),
    }
}

/// The authorities that exist only for the part that produced them, and that a rule of this kind reads. A joined graph
/// lacks them: the rule holds UNKNOWN with the named cause instead of deciding from a weaker path (the imports that a
/// rule falls back to without written doors, or the limits of an unknown profile). The match has no wildcard: a new
/// rule kind does not compile until it states what it reads.
pub(crate) fn authorities(rule: &Rule) -> &'static [Authority] {
    match rule {
        Rule::CompleteRequires(_) | Rule::InterfaceBoundary(_) => {
            &[Authority::ProfileLimits, Authority::WrittenDoors]
        }
        Rule::ForbiddenConstruct(_) => &[Authority::ProfileLimits, Authority::ConstructEvidence],
        Rule::ForbiddenDependency(_) => &[Authority::ProfileLimits],
        Rule::UnusedPublic(_) => &[Authority::PublicItems],
        Rule::NoComponentCycles(_)
        | Rule::LayerOrder(_)
        | Rule::SiblingIsolation(_)
        | Rule::ExternalDependencyScope(_)
        | Rule::CompleteExternalScope(_)
        | Rule::SignatureConformity(_)
        | Rule::CompleteAssignment(_)
        | Rule::RootLayout(_)
        | Rule::Limit(_) => &[],
    }
}
