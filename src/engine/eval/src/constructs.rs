// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Forbidden construct rows from Eval's shared construct matcher (AD-408).

use std::collections::BTreeMap;

use archkeel_contract::{ForbiddenConstruct, Rule};
use archkeel_facts::identity::{stable_id, Part};
use archkeel_model::{Cause, ConstructSite, Model, Reason};

use crate::construct_match::ConstructMatch;
use crate::proof::Scope;
use crate::scope_order::{read_rule, AssessedHolds};
use crate::violation::{Check, ConstructViolation, Violation};

/// One automatic construct inventory, with its coverage but no verdict.
pub struct EngineeringObservation<'m> {
    /// The identity of the automatic check.
    pub id: &'m str,
    /// Explicit nonbinding effect for user-declared observations.
    pub effect: Option<archkeel_contract::RuleEffect>,
    /// The original Model observations, including sites covered by a declared exception.
    pub sites: Vec<&'m ConstructSite>,
    /// Non-binding file readings or warning sites selected by Eval.
    pub files: Vec<crate::FileReading>,
    /// Every reason the inventory can be incomplete.
    pub holds: Vec<Reason>,
}

impl EngineeringObservation<'_> {
    /// Whether the scan established coverage of this construct in its namespace.
    pub fn complete(&self) -> bool {
        self.holds.is_empty()
    }
}

pub(crate) fn observations<'m>(
    model: &'m Model,
    scope: &Scope,
    tree_hold: Option<&Reason>,
    test_scope: Option<&Reason>,
) -> Vec<EngineeringObservation<'m>> {
    let mut groups = crate::file_size::observations(model, scope, tree_hold);
    if !crate::selection::structural(model.contract()) {
        return groups;
    }
    for rule in model.default_rules() {
        let Rule::ForbiddenConstruct(spec) = rule else {
            continue;
        };
        let assessment = crate::construct_match::assess(model, spec);
        let mut holds = read_rule(
            model,
            rule,
            true,
            scope,
            AssessedHolds {
                assessed: Some(assessment.holds),
                written: None,
            },
        );
        holds.extend(assessment.matching_hold);
        holds.extend(tree_hold.cloned());
        holds.extend(
            test_scope
                .filter(|_| crate::gap_effects::reads_excluded_sources(model, rule))
                .cloned(),
        );
        let sites: Vec<_> = assessment.matched.into_iter().map(|m| m.site).collect();
        if sites.iter().any(|site| site.evidence.is_empty()) {
            holds.push(Cause::Receipt("a construct has no source evidence").into());
        }
        groups.push(EngineeringObservation {
            id: spec.head().id().as_text(),
            effect: None,
            files: Vec::new(),
            sites,
            holds,
        });
    }
    groups
}

pub(crate) fn check(
    id: &str,
    rule: &ForbiddenConstruct,
    matches: Vec<ConstructMatch<'_>>,
    hold: Option<Reason>,
) -> Check {
    let mut found: BTreeMap<(String, Vec<String>, String), ConstructViolation> = BTreeMap::new();
    for matched in matches {
        if !matched.known {
            continue;
        }
        let site = matched.site;
        let identity = if rule.selector().is_some() || site.evidence.is_empty() {
            vec![site.id.clone()]
        } else {
            site.evidence.clone()
        };
        let key = (site.owner.clone(), identity, site.construct.clone());
        let prefix = if rule.selector().is_some() {
            "VIO-SELECTOR"
        } else {
            "VIO"
        };
        let row = found.entry(key).or_insert_with(|| ConstructViolation {
            id: stable_id(prefix, &[Part::Text(id), Part::Text(&site.id)]),
            rule: id.to_owned(),
            source: rule.source().as_text().to_owned(),
            owner: site.owner.clone(),
            construct: site.construct.clone(),
            facts: Vec::new(),
            evidence: site.evidence.clone(),
            provenance: if rule.selector().is_some() {
                rule.head().provenance().to_vec()
            } else {
                Vec::new()
            },
            selector: rule.selector().clone(),
        });
        row.facts.push(site.id.clone());
    }
    let mut rows: Vec<Violation> = found
        .into_values()
        .map(|mut row| {
            row.facts.sort();
            row.facts.dedup();
            Violation::Construct(Box::new(row))
        })
        .collect();
    rows.sort_by(|a, b| a.id().cmp(b.id()));
    Check {
        violations: rows,
        holds: hold.into_iter().collect(),
    }
}
