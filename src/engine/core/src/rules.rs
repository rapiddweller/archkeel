// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Evaluate the rules once and give their outcomes to sections and the ruling.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::{head_of, Contract};
use archkeel_facts::reason::GapKind;
use archkeel_model::{Cause, Graph, Model, Reason, UmlTarget};
use archkeel_report::{answer_sections, Named, Ruling, Section, SectionAnswer};

/// The report and section rows from one evaluation.
pub(crate) struct Ruled {
    pub(crate) ruling: Ruling,
    pub(crate) links: BTreeMap<String, BTreeSet<String>>,
    pub(crate) sections: Vec<SectionAnswer>,
}

/// Core-owned pre-evaluation inputs gathered before Eval decides the run and Report renders a ruling.
#[derive(Default)]
pub(crate) struct CoreInputs {
    pub(crate) rules: BTreeMap<String, Reason>,
    pub(crate) notes: BTreeMap<&'static str, String>,
    pub(crate) contract: Option<(String, GapKind)>,
    pub(crate) hold: Option<Reason>,
    pub(crate) uml: Option<(String, UmlTarget)>,
    pub(crate) fixed_runtime_load:
        Option<archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule>,
}

/// Missing inputs for the base comparison and source coverage.
#[derive(Default)]
pub(crate) struct Holds {
    pub(crate) window_reviews: Option<archkeel_eval::WindowReviews>,
    pub(crate) base: Option<String>,
    pub(crate) excluded_tests: Option<(Option<String>, String)>,
    pub(crate) allowance_paths: Vec<String>,
}

pub(crate) fn ruling(
    contract: Option<&Contract>,
    model: Result<&Model, &Reason>,
    graph: Result<&Graph, Reason>,
    mut inputs: CoreInputs,
    holds: Holds,
    keep_links: bool,
    requested: &[Section],
) -> Result<Ruled, String> {
    if let Some(why) = holds.base {
        inputs.rules.insert(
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
        inputs.rules.insert(id, reason.clone());
        reason
    });
    let uml = inputs.uml.take();
    let rows = archkeel_eval::evaluate_verification(archkeel_eval::VerificationRequest {
        model: model.map_err(|reason| (reason, contract)),
        tree_hold: inputs.hold.as_ref(),
        test_scope: test_scope.as_ref(),
        uml: uml.as_ref().map(|(id, target)| (id.clone(), target)),
        fixed: inputs.fixed_runtime_load.as_ref(),
        window_reviews: holds.window_reviews.as_ref(),
    });
    inputs.rules.extend(crate::hygiene::rule_allowances(
        &holds.allowance_paths,
        &rows,
    ));
    let evaluated = archkeel_eval::decide_run(archkeel_eval::RunDecisionRequest {
        rows,
        model,
        contract_gap: inputs.contract.is_some(),
        named_checks: &inputs.rules,
        test_scope: test_scope.as_ref(),
    })
    .map_err(|gap| format!("eval could not prove the passing run: {gap:?}"))?;
    let named = Named {
        rules: inputs.rules,
        notes: inputs.notes,
        contract: inputs.contract,
        fixed_runtime_load: inputs.fixed_runtime_load,
    };
    let (ruling, links) = archkeel_report::render_ruling(model.ok(), named, &evaluated, keep_links)
        .map_err(|error| error.to_string())?;
    let sections = answer_sections(
        (graph, model.map_err(Clone::clone)),
        evaluated.rows().rules(),
        requested,
    );
    Ok(Ruled {
        ruling,
        links,
        sections,
    })
}

/// The gaps of the run: without a model the reason of each rule of the contract. Without a contract, the
/// contract is the gap.
pub(crate) fn named(contract: Option<&Contract>, model: Result<&Model, Reason>) -> CoreInputs {
    let Some(contract) = contract else {
        let missing = Reason::MissingInput(archkeel_model::Input::Contract);
        return CoreInputs {
            contract: Some((missing.to_string(), archkeel_model::gap_kind(&missing))),
            ..CoreInputs::default()
        };
    };
    let mut rules: BTreeMap<String, Reason> = BTreeMap::new();
    if let Err(reason) = model {
        let root = contract
            .rules()
            .iter()
            .map(|rule| head_of(rule).id().as_text());
        for id in root {
            rules.insert(id.to_owned(), reason.clone());
        }
        return CoreInputs {
            rules,
            ..CoreInputs::default()
        };
    }
    CoreInputs {
        rules,
        ..CoreInputs::default()
    }
}
