// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Evaluate the rules once and give their outcomes to sections and the ruling.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::{head_of, Contract};
use archkeel_facts::reason::GapKind;
use archkeel_model::{Cause, Graph, ModelTree, Reason, Unsupported};
use archkeel_report::Section;
use archkeel_report::{Named, Ruling};

use archkeel_report::{answer_sections, SectionAnswer};

/// The report and section rows from one evaluation.
pub(crate) struct Ruled {
    pub(crate) ruling: Ruling,
    pub(crate) links: BTreeMap<String, BTreeSet<String>>,
    pub(crate) sections: Vec<SectionAnswer>,
}

/// Missing inputs for the base comparison and source coverage.
#[derive(Default)]
pub(crate) struct Holds {
    pub(crate) base: Option<String>,
    pub(crate) excluded_tests: Option<(Option<String>, String)>,
    pub(crate) allowance_paths: Vec<String>,
}

pub(crate) fn ruling(
    models: Result<&ModelTree, &Reason>,
    graph: Result<&Graph, Reason>,
    mut named: Named,
    holds: Holds,
    keep_links: bool,
    requested: &[Section],
) -> Result<Ruled, String> {
    if let Some(why) = holds.base {
        named.rules.insert(
            "base".to_owned(),
            Cause::InputHold(GapKind::Base, why).into(),
        );
    }
    let test_scope = holds.excluded_tests.map(|(part, why)| {
        let reason = Reason::from(Cause::InputHold(GapKind::ImplicitTestExclusion, why));
        let id = part.map_or_else(
            || "source_scope".to_owned(),
            |part| format!("source_scope/{part}"),
        );
        named.rules.insert(id, reason.clone());
        reason
    });
    let uml = named.uml.take();
    let evaluated = archkeel_eval::evaluate_verification(archkeel_eval::VerificationRequest {
        models,
        tree_hold: named.hold.as_ref(),
        test_scope: test_scope.as_ref(),
        uml: uml.as_ref().map(|(id, target)| (id.clone(), target)),
        fixed: named.fixed_runtime_load.as_ref(),
    });
    named.rules.extend(crate::hygiene::rule_allowances(
        &holds.allowance_paths,
        &evaluated,
    ));
    let sections = answer_sections(
        (graph, models.map(ModelTree::root).map_err(Clone::clone)),
        evaluated.rules(),
        requested,
    );
    if models.is_ok()
        && named.contract.is_none()
        && evaluated
            .rules()
            .iter()
            .all(|(_, outcomes)| outcomes.is_empty())
        && !evaluated.has_uml()
        && named.rules.is_empty()
    {
        named.contract = Some(Reason::Unsupported(Unsupported::NoRules).to_string());
        named.contract_kind = Some(GapKind::NoDecidedRule);
    }
    let evaluated = archkeel_eval::decide_run(archkeel_eval::RunDecisionRequest {
        rows: evaluated,
        models,
        contract_gap: named.contract.is_some(),
        named_checks: &named.rules,
        test_scope: test_scope.as_ref(),
    })
    .map_err(|gap| format!("eval could not prove the passing run: {gap:?}"))?;
    let (ruling, links) = archkeel_report::render_ruling(models.ok(), named, evaluated, keep_links)
        .map_err(|error| error.to_string())?;
    Ok(Ruled {
        ruling,
        links,
        sections,
    })
}

/// The gaps of the run: without a model the reason of each rule of the contract. Without a contract, the
/// contract is the gap.
pub(crate) fn named(contract: Option<&Contract>, models: Result<&ModelTree, Reason>) -> Named {
    let Some(contract) = contract else {
        let missing = Reason::MissingInput(archkeel_model::Input::Contract);
        return Named {
            contract: Some(missing.to_string()),
            contract_kind: Some(archkeel_model::gap_kind(&missing)),
            ..Named::default()
        };
    };
    let mut rules: BTreeMap<String, Reason> = BTreeMap::new();
    if let Err(reason) = models {
        {
            let root = contract
                .rules()
                .iter()
                .map(|rule| head_of(rule).id().as_text());
            for id in root {
                rules.insert(id.to_owned(), reason.clone());
            }
            return Named {
                rules,
                ..Named::default()
            };
        }
    }
    Named {
        rules,
        notes: BTreeMap::new(),
        contract: None,
        contract_kind: None,
        hold: None,
        uml: None,
        fixed_runtime_load: None,
    }
}
