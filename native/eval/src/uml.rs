// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decide the UML target from comparisons and coverage (AD-494).

use std::collections::BTreeSet;

use archkeel_contract::{
    Entity, EntityKind, PresenceKind, Relationship, RelationshipKind, Target, VisibilityKind,
};
use archkeel_model::{read_uml_tree, Model, ModelTree, Reason, UmlFacts, UmlGap, UmlTarget};

use crate::decide::{Conformity, RuleResult};
use crate::uml_assessment::{Assessed, UmlDiff};

/// The verdict of a UML target.
pub enum UmlOutcome {
    /// Each comparison matches and the run covers the target.
    Pass,
    /// At least one comparison proves a difference.
    Fail(Vec<UmlDiff>),
    /// The comparison or its coverage is incomplete.
    Unknown(UmlGap),
}

/// The UML rule and the comparisons that support it.
pub struct UmlResult {
    /// The outcome of the comparison.
    pub comparison: UmlOutcome,
    /// The verdict and its evidence.
    pub result: RuleResult,
}

/// Decide a UML target against the root model of its tree.
pub fn decide_uml(tree: &ModelTree, target: &UmlTarget, test_scope: Option<&Reason>) -> UmlResult {
    let comparison = match target {
        UmlTarget::Compare(declared) => match read_uml_tree(tree, declared) {
            Ok(target) => compare(tree.root(), &target, test_scope),
            Err(gap) => UmlOutcome::Unknown(gap),
        },
        UmlTarget::Gap(gap) => UmlOutcome::Unknown(gap.clone()),
    };
    let conformity = match comparison {
        UmlOutcome::Pass => Conformity::Pass,
        UmlOutcome::Fail(_) => Conformity::Fail,
        UmlOutcome::Unknown(_) => Conformity::Unknown,
    };
    let model = tree.root();
    let (result, window_hold) = RuleResult::new(conformity).linked(model, model.uml_edge_windows());
    let comparison = window_hold.map_or(comparison, |reason| {
        UmlOutcome::Unknown(UmlGap::Incomplete(reason.to_string()))
    });
    let result = result.approved(
        model
            .graph()
            .windows()
            .values()
            .filter_map(|window| window.approval.as_ref()),
    );
    UmlResult { comparison, result }
}

fn compare(model: &Model, target: &Target, test_scope: Option<&Reason>) -> UmlOutcome {
    let modules: Vec<&str> = target
        .entities()
        .iter()
        .filter(|item| *item.kind() == EntityKind::Module)
        .map(|item| item.qualified_name().as_str())
        .collect();
    let facts = UmlFacts::of(model, &modules);
    let written_complete = test_scope.is_none() && facts.written_complete();
    let mut found = Vec::new();
    for entity in target.entities() {
        found.extend(entity_assessment(&facts, target, entity));
    }
    for edge in target.relationships() {
        if *edge.kind() != RelationshipKind::Requires {
            found.push(relationship(&facts, target, edge, written_complete));
        }
    }
    for scope in target.scopes() {
        if scope
            .relationship_kinds()
            .contains(&RelationshipKind::Imports)
        {
            if let Some(gap) = facts.import_gap() {
                found.push(Assessed::Unknown(gap));
                continue;
            }
        }
        found.extend(crate::uml_scope::scope(&facts, target, scope));
    }
    decide(&facts, found, test_scope)
}

fn decide(
    facts: &UmlFacts<'_>,
    assessments: Vec<Assessed>,
    test_scope: Option<&Reason>,
) -> UmlOutcome {
    if assessments.is_empty() {
        return UmlOutcome::Unknown(UmlGap::NothingCompared);
    }
    let mut diffs = Vec::new();
    let mut kinds = BTreeSet::new();
    let mut count = 0;
    let mut absent = BTreeSet::new();
    for item in assessments {
        match item {
            Assessed::Pass => {}
            Assessed::Fail(diff) => diffs.push(diff),
            Assessed::Unknown(kind) => {
                count += 1;
                kinds.insert(kind);
            }
            Assessed::Absent(symbol) => {
                count += 1;
                kinds.insert("absent symbol: the symbol inventory is not complete".to_owned());
                absent.insert(symbol);
            }
        }
    }
    if !diffs.is_empty() {
        return UmlOutcome::Fail(diffs);
    }
    if count > 0 {
        return UmlOutcome::Unknown(UmlGap::Undecided {
            count,
            kinds: kinds.into_iter().collect(),
            absent: absent.into_iter().collect(),
        });
    }
    let coverage = test_scope.map_or_else(|| facts.coverage(), |reason| Err(reason.clone()));
    match coverage {
        Ok(()) => UmlOutcome::Pass,
        Err(reason) => UmlOutcome::Unknown(UmlGap::Incomplete(reason.to_string())),
    }
}

fn entity_assessment(facts: &UmlFacts<'_>, target: &Target, item: &Entity) -> Vec<Assessed> {
    if *item.kind() == EntityKind::Component {
        return Vec::new();
    }
    // A referenced endpoint without metadata names no obligation of its own.
    if *item.presence() == PresenceKind::Referenced && plain(item) {
        return Vec::new();
    }
    match item.kind() {
        EntityKind::Module => {}
        EntityKind::Package => return vec![Assessed::Unknown("package entity".to_owned())],
        _ => return crate::uml_symbols::assess(facts, target, item),
    }
    let found = facts.modules(item.qualified_name(), item.language());
    if found.len() != 1 {
        return vec![Assessed::Unknown(
            "module entity without one module".to_owned(),
        )];
    }
    let mut result = vec![Assessed::Pass];
    let parent = item.parent_id().as_ref().and_then(|id| target.entity(id));
    if parent.is_some_and(|parent| *parent.kind() != EntityKind::Component) {
        result.push(Assessed::Unknown("module containment".to_owned()));
    }
    if !plain(item) {
        result.push(Assessed::Unknown("module detail".to_owned()));
    }
    result
}

fn relationship(
    facts: &UmlFacts<'_>,
    target: &Target,
    edge: &Relationship,
    written_complete: bool,
) -> Assessed {
    if *edge.kind() != RelationshipKind::Imports {
        return crate::uml_symbols::relationship(facts, target, edge, written_complete);
    }
    if let Some(gap) = facts.import_gap() {
        return Assessed::Unknown(gap);
    }
    let ends = (
        target.entity(edge.source_id()),
        edge.target_id().as_ref().and_then(|id| target.entity(id)),
    );
    let (Some(source), Some(end)) = ends else {
        return Assessed::Unknown("imports relationship endpoint".to_owned());
    };
    if *source.kind() != EntityKind::Module || *end.kind() != EntityKind::Module {
        return Assessed::Unknown("imports relationship endpoint that is not a module".to_owned());
    }
    let modules = (
        facts.modules(source.qualified_name(), source.language()),
        facts.modules(end.qualified_name(), end.language()),
    );
    let ([from], [to]) = (modules.0.as_slice(), modules.1.as_slice()) else {
        return Assessed::Unknown("imports relationship endpoint".to_owned());
    };
    if let Some(gap) = facts.unresolved_import_gap(|source| source == from.name()) {
        return Assessed::Unknown(gap);
    }
    if facts.has_edge(from.name(), to.name()) {
        return Assessed::Pass;
    }
    // A missing edge is a violation only in a complete written inventory.
    if !written_complete {
        return Assessed::Unknown("imports relationship coverage".to_owned());
    }
    Assessed::Fail(UmlDiff {
        subject: edge.id().as_text().to_owned(),
        fact: format!("{} -> {}", from.name(), to.name()),
        cause: if facts.has_call_edge(from.name(), to.name()) {
            "declared import is only a call-form import"
        } else {
            "declared import is absent"
        },
        evidence: vec![from.evidence().to_owned()],
    })
}

fn plain(entity: &Entity) -> bool {
    entity.signature().is_none()
        && *entity.visibility().kind() == VisibilityKind::Unknown
        && entity.annotation().is_none()
        && entity.modifiers().is_empty()
        && entity.initializer().is_none()
}
