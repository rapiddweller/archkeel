// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Assemble nonbinding observations and their coverage after assessment.

use archkeel_contract::{head_of, is_binding, Rule};
use archkeel_model::{Cause, ConstructSite, Model, Reason};

use crate::proof::Scope;
use crate::scope_order::{read_rule, AssessedHolds};

/// One engineering inventory, with its coverage but no verdict.
pub struct EngineeringObservation<'m> {
    /// The identity of the check.
    pub id: &'m str,
    /// Explicit nonbinding effect for user-declared observations.
    pub effect: Option<archkeel_contract::RuleEffect>,
    /// The original Model observations, including sites covered by a declared exception.
    pub sites: Vec<&'m ConstructSite>,
    /// Measurements or violations of a written rule.
    pub findings: Vec<crate::Violation>,
    /// The files that a file rule selected and read, counted before the warning filter.
    pub coverage: Option<crate::limit_check::FileCoverage>,
    /// Every reason the inventory can be incomplete.
    pub holds: Vec<Reason>,
}

impl<'m> EngineeringObservation<'m> {
    pub(crate) fn written(
        rule: &'m Rule,
        outcome: crate::Outcome,
        coverage: Option<crate::limit_check::FileCoverage>,
    ) -> Self {
        let found = outcome.into_observations();
        let head = head_of(rule);
        Self {
            id: head.id().as_text(),
            effect: *head.effect(),
            sites: Vec::new(),
            findings: found.violations,
            coverage,
            holds: found.holds,
        }
    }

    /// Whether the scan established coverage of the selected inputs.
    pub fn complete(&self) -> bool {
        self.holds.is_empty()
    }
}

pub(crate) fn observations<'m>(
    model: &'m Model,
    scope: &Scope,
    tree_hold: Option<&Reason>,
    test_scope: Option<&Reason>,
    mut groups: Vec<EngineeringObservation<'m>>,
) -> Vec<EngineeringObservation<'m>> {
    // The automatic inventory also retains uncertain sites and sites with a written exception.
    for rule in model
        .default_rules()
        .iter()
        .filter(|rule| !is_binding(rule))
    {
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
            findings: Vec::new(),
            coverage: None,
            sites,
            holds,
        });
    }
    groups
}
