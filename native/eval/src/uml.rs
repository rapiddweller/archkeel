// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decide the UML target from comparisons and coverage (AD-494).

use std::collections::BTreeSet;

use archkeel_contract::{
    CompletenessMode, Entity, EntityKind, PresenceKind, Relationship, RelationshipKind, Target,
    VisibilityKind,
};
use archkeel_model::{read_uml_tree, Model, ModelTree, Reason, UmlFacts, UmlGap, UmlTarget};

use crate::decide::{Conformity, RuleResult};
use crate::uml_assessment::{Assessed, UmlDiff};
use crate::WindowApprovals;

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
pub(crate) fn decide_uml(
    tree: &ModelTree,
    target: &UmlTarget,
    test_scope: Option<&Reason>,
    approvals: &WindowApprovals,
) -> UmlResult {
    let model = tree.root();
    let (comparison, holds, windows) = match target {
        UmlTarget::Compare(declared) => match read_uml_tree(tree, declared) {
            Ok(target) => {
                let relevant = test_scope.filter(|_| reads_excluded(model, &target));
                let (comparison, holds) = compare(model, &target, relevant);
                let windows = model.edge_windows(|module| reads_imports(&target, module));
                (comparison, holds, windows)
            }
            Err(gap) => missing(gap),
        },
        UmlTarget::Gap(gap) => missing(gap.clone()),
    };
    let conformity = match comparison {
        UmlOutcome::Pass => Conformity::Pass,
        UmlOutcome::Fail(_) => Conformity::Fail,
        UmlOutcome::Unknown(_) => Conformity::Unknown,
    };
    let mut result = RuleResult::new(conformity);
    result.add_holds(holds);
    let (result, window_hold) = result.linked(approvals, windows);
    let comparison = match (comparison, window_hold) {
        (UmlOutcome::Pass, Some(reason)) => {
            UmlOutcome::Unknown(UmlGap::Incomplete(reason.to_string()))
        }
        (comparison, _) => comparison,
    };
    UmlResult { comparison, result }
}

fn missing(gap: UmlGap) -> (UmlOutcome, Vec<Reason>, Vec<String>) {
    (
        UmlOutcome::Unknown(gap.clone()),
        vec![Reason::Uml(gap)],
        Vec::new(),
    )
}

fn reads_excluded(model: &Model, target: &Target) -> bool {
    model.excluded_sources().is_empty()
        || model.excluded_sources().iter().any(|source| {
            source.module.as_ref().is_none_or(|module| {
                reads_imports(target, module.as_str()) || reads_definitions(target, module.as_str())
            })
        })
}

fn reads_definitions(target: &Target, module: &str) -> bool {
    target.entities().iter().any(|entity| {
        if *entity.kind() == EntityKind::Component
            || (*entity.presence() == PresenceKind::Referenced && plain(entity))
        {
            return false;
        }
        crate::uml_scope::definition_module(target, entity).is_none_or(|name| name == module)
    }) || target.relationships().iter().any(|edge| {
        *edge.kind() != RelationshipKind::Requires
            && [
                target.entity(edge.source_id()),
                edge.target_id().as_ref().and_then(|id| target.entity(id)),
            ]
            .into_iter()
            .any(|entity| {
                entity
                    .and_then(|entity| crate::uml_scope::definition_module(target, entity))
                    .is_none_or(|name| name == module)
            })
    }) || target.scopes().iter().any(|scope| {
        target.entity(scope.scope_id()).is_none_or(|owner| {
            let module_scope = *owner.kind() == EntityKind::Module;
            match owner.kind() {
                EntityKind::Module | EntityKind::Package | EntityKind::Component => {
                    owner.qualified_name() == module
                        || (*scope.mode() == CompletenessMode::Closed
                            && crate::uml_scope::within(
                                owner.qualified_name(),
                                module_scope,
                                module,
                            ))
                }
                _ => crate::uml_scope::definition_module(target, owner)
                    .is_none_or(|name| name == module),
            }
        })
    })
}

fn reads_imports(target: &Target, module: &str) -> bool {
    target.relationships().iter().any(|edge| {
        *edge.kind() == RelationshipKind::Imports
            && target
                .entity(edge.source_id())
                .is_none_or(|source| source.qualified_name() == module)
    }) || target.scopes().iter().any(|scope| {
        scope
            .relationship_kinds()
            .contains(&RelationshipKind::Imports)
            && target.entity(scope.scope_id()).is_none_or(|owner| {
                crate::uml_scope::within(
                    owner.qualified_name(),
                    *owner.kind() == EntityKind::Module,
                    module,
                )
            })
    })
}

fn compare(
    model: &Model,
    target: &Target,
    test_scope: Option<&Reason>,
) -> (UmlOutcome, Vec<Reason>) {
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
) -> (UmlOutcome, Vec<Reason>) {
    if assessments.is_empty() {
        return (
            UmlOutcome::Unknown(UmlGap::NothingCompared),
            vec![Reason::Uml(UmlGap::NothingCompared)],
        );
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
    let undecided = (count > 0).then(|| UmlGap::Undecided {
        count,
        kinds: kinds.into_iter().collect(),
        absent: absent.into_iter().collect(),
    });
    let coverage = facts.coverage().err();
    let holds = undecided
        .iter()
        .cloned()
        .map(Reason::Uml)
        .chain(test_scope.cloned())
        .chain(coverage.iter().cloned())
        .collect();
    let outcome = if !diffs.is_empty() {
        UmlOutcome::Fail(diffs)
    } else if let Some(gap) = undecided {
        UmlOutcome::Unknown(gap)
    } else if let Some(reason) = test_scope.or(coverage.as_ref()) {
        UmlOutcome::Unknown(UmlGap::Incomplete(reason.to_string()))
    } else {
        UmlOutcome::Pass
    };
    (outcome, holds)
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_uml_target_reads_exclusions_only_in_its_own_scope() -> Result<(), String> {
        let subject = "shop.src.data.local_x2e_ts";
        let contract = crate::tests::contract(|raw| {
            raw["rules"] = json!([]);
            raw["declarations"] = json!({"uml": {
                "schema_version": "1.1.0", "relationships": [], "scopes": [],
                "entities": [{"id": "module", "kind": "module", "qualified_name": subject,
                    "language": "typescript", "presence": "planned", "provenance": ["target.md"],
                    "responsibilities": ["Own these declarations."], "parent_id": "COMP-DATA",
                    "file_path": "src/data/local.ts"}]
            }});
        })
        .ok_or("UML contract refused")?;
        let target = contract
            .declarations()
            .as_ref()
            .and_then(|d| d.uml().as_ref())
            .ok_or("UML target missing")?;
        let hold = Reason::from(archkeel_model::Cause::Receipt("a test source was excluded"));
        for (excluded, affected) in [
            (Some("shop.src.other_test_x2e_ts"), false),
            (Some(subject), true),
            (None, true),
        ] {
            let archived = crate::tests::reply_or_refusal(|_| {})?;
            let mut observed = archived.reply().clone();
            observed
                .facts
                .excluded_sources
                .push(archkeel_facts::envelope::ExcludedSource {
                    path: "src/other.test.ts".to_owned(),
                    module: excluded.map(archkeel_facts::ids::ModuleName::new),
                });
            let reply = archkeel_store::ingest_typed(observed)?;
            let model = Model::derive(&contract, &reply, crate::tests::shop_settings())
                .map_err(|why| why.to_string())?;
            assert_eq!(reads_excluded(&model, target), affected);
            assert!(!reads_imports(target, subject));
            let (outcome, holds) = compare(&model, target, affected.then_some(&hold));
            assert_eq!(holds.contains(&hold), affected);
            assert_eq!(matches!(outcome, UmlOutcome::Pass), !affected);
        }
        Ok(())
    }
}
