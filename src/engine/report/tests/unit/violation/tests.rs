// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

fn private_import(symbol: Option<&str>) -> Violation {
    Violation::PrivateImport {
        id: "VIO-1".to_owned(),
        rule: "INTERFACE".to_owned(),
        cited: archkeel_eval::cited_testing::cited(
            Some("IMP-1"),
            ("app.client", "app.impl"),
            (Some("COMP-CLIENT"), Some("COMP-SERVICE")),
            &["EVD-1"],
        ),
        symbol: symbol.map(str::to_owned),
        source_component: "shop".to_owned(),
        target_component: "COMP-SERVICE".to_owned(),
        target_has_public: true,
    }
}

fn step(from: &str, to: &str, evidence: &[&str]) -> archkeel_eval::CycleStep {
    archkeel_eval::CycleStep {
        possible: false,
        from: from.to_owned(),
        to: to.to_owned(),
        from_component: None,
        to_component: None,
        imports: evidence.iter().map(|e| format!("IMP-{e}")).collect(),
        evidence: evidence.iter().map(|e| (*e).to_owned()).collect(),
    }
}

/// #1657, the shape of pydantic-core: the sorted members are no path (no import
/// `argument_markers -> build_tools`). The row keeps the sorted set as its baseline identity
/// and gives the closed path in import order, with one import site for each step.
#[test]
fn a_cycle_names_its_closed_path_in_import_order_and_its_sorted_members() {
    let members = ["argument_markers", "build_tools", "root", "tools"].map(str::to_owned);
    let cycle = archkeel_eval::Cyclic {
        id: "VIO-C".to_owned(),
        rule: "NO-CYCLES".to_owned(),
        members: members.to_vec(),
        facts: ["IMP-E1", "IMP-E2", "IMP-E3", "IMP-E4"]
            .map(str::to_owned)
            .to_vec(),
        evidence: ["E1", "E2", "E3", "E4"].map(str::to_owned).to_vec(),
        edges: None,
        path: vec![
            step("argument_markers", "tools", &["E3"]),
            step("tools", "root", &["E4", "E2"]),
            step("root", "argument_markers", &["E1"]),
        ],
    };
    let model = crate::run_tests::model(&crate::run_tests::contract(&[]), true);
    let detail = ViolationDetail::of(&Violation::Cycle(Box::new(cycle)), Some(&model));
    assert_eq!(
        detail.source,
        "argument_markers -> build_tools -> root -> tools"
    );
    assert_eq!(detail.target.as_deref(), Some("argument_markers"));
    assert_eq!(detail.evidence_origin, FindingOrigin::Observed);
    assert_eq!(detail.members.as_deref(), Some(&members[..]));
    let path: Vec<(&str, &str, Option<&str>, usize)> = detail
        .path
        .iter()
        .flatten()
        .map(|s| {
            (
                s.from.as_str(),
                s.to.as_str(),
                s.evidence.as_deref(),
                s.imports,
            )
        })
        .collect();
    assert_eq!(
        path,
        [
            ("argument_markers", "tools", Some("E3"), 1),
            ("tools", "root", Some("E4"), 2),
            ("root", "argument_markers", Some("E1"), 1),
        ]
    );
    assert!(ViolationDetail::of(&private_import(None), Some(&model))
        .path
        .is_none());
}

#[test]
fn a_private_import_names_its_source_target_symbol_and_evidence() {
    let model = crate::run_tests::model(&crate::run_tests::contract(&[]), true);
    let named = ViolationDetail::of(&private_import(Some("Secret")), Some(&model));
    assert_eq!(named.components(), (Some("shop"), None));
    assert_eq!(named.id.as_deref(), Some("VIO-1"));
    assert_eq!(named.fact_ids, ["IMP-1"]);
    assert_eq!(named.source, "app.client");
    assert_eq!(named.target.as_deref(), Some("app.impl:Secret"));
    assert_eq!(named.cause, "missing provider publication");
    assert_eq!(named.evidence, ["EVD-1"]);
    let module = ViolationDetail::of(&private_import(None), Some(&model));
    assert_eq!(module.target.as_deref(), Some("app.impl"));
}

/// #3055, owner decision of 24 December 2026: a FAIL of an open rule names the field `ecosystem`
/// as the way to make the rule exact, and it names the uses in the words of that field. A rule is
/// also open with one use when its sources have two languages and none of them is the ecosystem of
/// that use. A definite FAIL keeps its text.
#[test]
fn a_finding_of_an_open_rule_names_its_uses_and_the_ecosystem_field() {
    use archkeel_facts::language::{Ecosystem, Library};
    let cited = || {
        archkeel_eval::cited_testing::cited(
            Some("IMP-1"),
            ("native.a", "toml"),
            (Some("COMP-RS"), None),
            &["EVD-1"],
        )
    };
    let outside = |readings: Vec<Library>| Violation::OutsideScope {
        id: "VIO-1".to_owned(),
        rule: "SCOPE".to_owned(),
        dependency: "toml".to_owned(),
        cited: cited(),
        readings,
    };
    let undeclared = |readings: Vec<Library>| Violation::Undeclared {
        id: "VIO-2".to_owned(),
        rule: "R".to_owned(),
        source: "native".to_owned(),
        dependency: "toml".to_owned(),
        cited: cited(),
        readings,
    };
    let cause = |violation: Violation| ViolationDetail::of(&violation, None).cause().to_owned();
    assert_eq!(cause(outside(vec![])), "dependency outside scope");
    assert_eq!(cause(undeclared(vec![])), "undeclared external dependency");
    let way_out = "set the rule field `ecosystem` to make the rule exact";
    let two = vec![Ecosystem::Cargo.library(), Ecosystem::PyPI.library()];
    assert_eq!(
        cause(outside(two.clone())),
        format!(
            "dependency outside scope; the rule does not say which library it means \
             (used here: \"cargo\", \"pypi\"); {way_out}"
        )
    );
    assert_eq!(
        cause(undeclared(two)),
        format!(
            "undeclared external dependency; the rule does not say which library it means \
             (used here: \"cargo\", \"pypi\"); {way_out}"
        )
    );
    // One use outside the ecosystems of two source languages: the text is true and names the use.
    assert_eq!(
        cause(outside(vec![Ecosystem::Cargo.library()])),
        format!(
            "dependency outside scope; the rule does not say which library it means \
             (used here: \"cargo\"); {way_out}"
        )
    );
    let python = Ecosystem::Standard(archkeel_facts::language::Language::Python);
    assert!(
        cause(undeclared(vec![python.library()])).contains(r#"(used here: {"standard":"python"})"#)
    );
}
