// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Assemble nonbinding observations and their coverage after assessment.

use archkeel_contract::Rule;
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
    /// Non-binding file readings or warning sites selected by Eval.
    pub files: Vec<crate::FileReading>,
    /// The files that a file rule selected and read, counted before the warning filter.
    pub coverage: Option<crate::measured_limit::FileCoverage>,
    /// Every reason the inventory can be incomplete.
    pub holds: Vec<Reason>,
}

impl EngineeringObservation<'_> {
    /// Whether the scan established coverage of the selected inputs.
    pub fn complete(&self) -> bool {
        self.holds.is_empty()
    }
}

pub(crate) fn requested(contract: &archkeel_contract::Contract) -> bool {
    crate::selection::structural(contract)
        || contract
            .rules()
            .iter()
            .any(|rule| !archkeel_contract::is_binding(rule))
}

pub(crate) fn observations<'m>(
    model: &'m Model,
    scope: &Scope,
    tree_hold: Option<&Reason>,
    test_scope: Option<&Reason>,
) -> Vec<EngineeringObservation<'m>> {
    let mut groups = file_observations(model, scope, tree_hold);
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
            coverage: None,
            sites,
            holds,
        });
    }
    groups
}

fn file_observations<'m>(
    model: &'m Model,
    scope: &Scope,
    tree_hold: Option<&Reason>,
) -> Vec<EngineeringObservation<'m>> {
    let mut groups = Vec::new();
    for rule in model
        .contract()
        .rules()
        .iter()
        .filter(|rule| !archkeel_contract::is_binding(rule))
    {
        let Rule::Limit(spec) = rule else { continue };
        let id = spec.head().id().as_text();
        let assessment = crate::measured_limit::assess(spec, model.file_size(id), Some(model));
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
        holds.extend(tree_hold.cloned());
        groups.push(EngineeringObservation {
            id,
            effect: *spec.effect(),
            sites: Vec::new(),
            files: assessment.files,
            coverage: assessment.coverage,
            holds,
        });
    }
    groups
}
