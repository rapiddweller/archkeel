// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// The words of the trojan horse reach rows (AD-664). The matching itself is planted end to end in
// `eval/src/trojan_horse_reach_tests.rs` and in the CLI plants.

use archkeel_facts::data::{GapEffect, TrojanHorseForm};
use archkeel_facts::vocab::SiteNamespace;

use super::{narrowed, Applied, TrojanHorseProblem, TrojanHorses};
use crate::gap_class::EffectGap;
use crate::gaps::{Window, WindowOrigin};
use std::collections::BTreeMap;

#[test]
fn each_problem_has_its_code_and_says_that_it_is_not_applied() {
    let problems = [
        (
            TrojanHorseProblem::Unmatched(String::new()),
            "trojan_horse_reach.unmatched",
        ),
        (
            TrojanHorseProblem::Ambiguous(2),
            "trojan_horse_reach.ambiguous",
        ),
        (
            TrojanHorseProblem::Repeated(vec!["D-2".to_owned()]),
            "trojan_horse_reach.repeated",
        ),
        (TrojanHorseProblem::Form, "trojan_horse_reach.invalid"),
        (
            TrojanHorseProblem::ChangesOutside("os".to_owned()),
            "trojan_horse_reach.invalid",
        ),
        (
            TrojanHorseProblem::LoadsNothing("p.x".to_owned()),
            "trojan_horse_reach.invalid",
        ),
        (
            TrojanHorseProblem::Exported(vec!["p.b".to_owned()]),
            "trojan_horse_reach.invalid",
        ),
        (
            TrojanHorseProblem::Unresolved(3),
            "trojan_horse_reach.invalid",
        ),
        (
            TrojanHorseProblem::UserCodeNamespace(SiteNamespace::Shared),
            "trojan_horse_reach.invalid",
        ),
        (
            TrojanHorseProblem::UserCodeNamespace(SiteNamespace::Default),
            "trojan_horse_reach.invalid",
        ),
        (
            TrojanHorseProblem::UserCodeImportState,
            "trojan_horse_reach.invalid",
        ),
    ];
    for (problem, code) in problems {
        assert_eq!(problem.code().as_str(), code, "{problem:?}");
        assert!(problem.text().contains("not applied"), "{problem:?}");
    }
    assert!(TrojanHorseProblem::Form
        .text()
        .contains("eval, exec, compile"));
}

fn applied() -> Applied {
    Applied {
        id: "D-1".to_owned(),
        rationale: "The text is a formula of numbers.".to_owned(),
        gap: "UNKNOWN-1".to_owned(),
        module: "p.a".to_owned(),
        form: Some(TrojanHorseForm::Loader),
        label: "loader".to_owned(),
        line: 12,
        loads: Vec::new(),
        edges: Vec::new(),
        changes: Vec::new(),
        user_code: false,
        covered: Vec::new(),
        effect: None,
        stated: GapEffect::EveryModule,
    }
}

#[test]
fn an_applied_declaration_names_its_site() {
    assert_eq!(applied().site(), "D-1 (p.a:12 loader)");
}

#[test]
fn an_applied_declaration_keeps_the_original_effect_of_a_window() {
    let declaration = applied();
    let id = declaration.gap.clone();
    let declarations = TrojanHorses::from_decisions([(declaration, Vec::new())], Vec::new());
    let original = EffectGap {
        id: id.clone(),
        effect: GapEffect::EveryModule,
    };
    assert!(narrowed(&declarations, vec![original.clone()], &BTreeMap::new()).is_empty());

    let window = Window {
        id: id.clone(),
        cause: "runtime effect".to_owned(),
        action: "Bound the effect.",
        evidence: Vec::new(),
        file: None,
        line: None,
        window_kind: None,
        own_state_write: false,
        runtime_site: None,
        origin: WindowOrigin::Gap { id: id.clone() },
        source_module: None,
        diagnosis: None,
    };
    let windows = BTreeMap::from([(id, window)]);
    assert_eq!(
        narrowed(&declarations, vec![original.clone()], &windows),
        [original]
    );
}

#[test]
fn a_user_code_refusal_says_what_the_facts_contradict() {
    let shared = TrojanHorseProblem::UserCodeNamespace(SiteNamespace::Shared).text();
    assert!(shared.contains("names of the product"), "{shared}");
    let default = TrojanHorseProblem::UserCodeNamespace(SiteNamespace::Default).text();
    assert!(default.contains("names of its caller"), "{default}");
    let state = TrojanHorseProblem::UserCodeImportState.text();
    assert!(state.contains("changes the import system"), "{state}");
}
