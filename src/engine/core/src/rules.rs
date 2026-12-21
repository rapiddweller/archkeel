// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Evaluate the rules once and give their outcomes to sections and the ruling.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use archkeel_contract::Contract;
use archkeel_facts::data::file_sizes::FileSizeInventory;
use archkeel_facts::reason::GapKind;
use archkeel_model::{Cause, Graph, Model, Reason, UmlTarget};
use archkeel_report::{answer_sections, Named, Ruling, Section, SectionAnswer};
use archkeel_runner::PhaseClock;

/// The report and section rows from one evaluation.
pub(crate) struct Ruled {
    pub(crate) ruling: Ruling,
    pub(crate) links: BTreeMap<String, BTreeSet<String>>,
    pub(crate) sections: Vec<SectionAnswer>,
    pub(crate) times: RuleTimes,
}

/// The time of the rule evaluation in Eval and of the ruling in Report; zero without a clock.
pub(crate) struct RuleTimes {
    pub(crate) eval: Duration,
    pub(crate) report: Duration,
}

/// Core-owned pre-evaluation inputs gathered before Eval decides the run and Report renders a ruling.
#[derive(Default)]
pub(crate) struct CoreInputs<'a> {
    pub(crate) rules: BTreeMap<String, Reason>,
    pub(crate) notes: BTreeMap<&'static str, String>,
    pub(crate) contract: Option<(String, GapKind)>,
    pub(crate) hold: Option<Reason>,
    pub(crate) uml: Option<(String, UmlTarget)>,
    pub(crate) fixed_runtime_load:
        Option<archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule>,
    /// The clock of a measured run; `ruling` times Eval and Report with it.
    pub(crate) clock: Option<&'a PhaseClock>,
}

/// Missing inputs for the base comparison and source coverage.
#[derive(Default)]
pub(crate) struct Holds {
    pub(crate) window_reviews: Option<archkeel_eval::WindowReviews>,
    pub(crate) base: Option<String>,
    pub(crate) excluded_tests: Option<(Option<String>, String)>,
    pub(crate) allowance_path: Option<String>,
}

pub(crate) fn ruling(
    scan: Option<(&Contract, &FileSizeInventory)>,
    model: Result<&Model, &Reason>,
    graph: Result<&Graph, Reason>,
    mut inputs: CoreInputs<'_>,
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
    let evaluating = inputs.clock.map(PhaseClock::peek);
    let rows = archkeel_eval::evaluate_verification(archkeel_eval::VerificationRequest {
        model: model.map_err(|reason| (reason, scan)),
        tree_hold: inputs.hold.as_ref(),
        test_scope: test_scope.as_ref(),
        uml: uml.as_ref().map(|(id, target)| (id.clone(), target)),
        fixed: inputs.fixed_runtime_load.as_ref(),
        window_reviews: holds.window_reviews.as_ref(),
    });
    if let (Ok(model), Some(path)) = (model, holds.allowance_path.as_deref()) {
        inputs.rules.extend(crate::hygiene::rule_allowances(
            path,
            model.contract(),
            &rows,
        ));
    }
    let evaluated = archkeel_eval::decide_run(archkeel_eval::RunDecisionRequest {
        rows,
        model,
        contract_gap: inputs.contract.is_some(),
        named_checks: &inputs.rules,
        test_scope: test_scope.as_ref(),
    })
    .map_err(|gap| format!("eval could not prove the passing run: {gap:?}"))?;
    let eval_time = PhaseClock::peek_elapsed(inputs.clock, evaluating);
    let reporting = inputs.clock.map(PhaseClock::peek);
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
        times: RuleTimes {
            eval: eval_time,
            report: PhaseClock::peek_elapsed(inputs.clock, reporting),
        },
    })
}
