// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use crate::capability::Capability;
use crate::engine::tests::nodes_of;
use archkeel_facts::language::Language;
use serde_json::{json, Value};

#[test]
fn a_kind_word_outside_the_grammar_has_no_retirement_or_catalog_entry() {
    let word = "allowed_dependencies";
    let mut root = archkeel_contract::testing::node("shop");
    root["rules"] = serde_json::json!([{"kind": word}]);
    let error = archkeel_contract::testing::tree(&[("", root)]).unwrap_err();
    assert!(!error.is_retired(), "{error}");
    assert!(
        error.to_string().contains("rules[0].kind is unsupported"),
        "{error}"
    );
    let mut output = Vec::new();
    write(false, &mut output).unwrap();
    let catalog: serde_json::Value = serde_json::from_slice(&output).unwrap();
    let rules = catalog["rules"].as_array().unwrap();
    assert_eq!(rules.len(), rule_forms().count());
    assert!(rules.iter().all(|rule| rule["kind"] != word));
}

#[test]
fn catalog_covers_every_language_for_each_rule_and_limit() {
    let catalog = Catalog::new();
    for profile in Language::ALL {
        let name = profile.as_str();
        assert!(catalog.languages.contains(&name));
        assert!(catalog.contract_limits.contains_key(name));
        for entry in &catalog.rules {
            assert!(
                entry.status.get(name) == Some(&Capability::rule_support(profile, entry.form.kind))
            );
        }
        for entry in &catalog.built_in {
            assert!(entry.status.get(name) == Some(&RuleSupport::Decided));
        }
    }
}

#[test]
fn catalog_reports_the_committed_import_and_symbol_boundaries() {
    let catalog = Catalog::new();
    let rule = |kind| {
        catalog
            .rules
            .iter()
            .find(|entry| entry.form.kind == kind)
            .expect("the rule form exists")
    };
    assert!(rule(RuleKind::ForbiddenDependency).status["python"] == RuleSupport::Decided);
    assert!(
        rule(RuleKind::ForbiddenDependency).status["typescript"]
            == RuleSupport::WithoutTargetSymbol
    );
    assert!(rule(RuleKind::ForbiddenDependency).status["dart"] == RuleSupport::WithoutTargetSymbol);
    for language in ["typescript", "dart"] {
        assert!(rule(RuleKind::ForbiddenConstruct).status[language] == RuleSupport::Refused);
    }
    assert!(rule(RuleKind::ForbiddenConstruct).status["python"] == RuleSupport::Decided);
    assert!(rule(RuleKind::UnusedPublic).status["python"] == RuleSupport::Decided);
    assert!(rule(RuleKind::UnusedPublic).status["typescript"] == RuleSupport::Decided);
    assert!(rule(RuleKind::UnusedPublic).status["dart"] == RuleSupport::Refused);
    assert!(rule(RuleKind::UnusedPublic).status["rust"] == RuleSupport::CompilerFactsRequired);
    assert!(rule(RuleKind::ForbiddenConstruct).status["rust"] == RuleSupport::Refused);
    assert!(catalog.rules.iter().all(|entry| entry
        .status
        .values()
        .any(|status| *status != RuleSupport::Refused)));
}

#[test]
fn catalog_conditions_match_contract_admission() {
    let mut output = Vec::new();
    write(false, &mut output).unwrap();
    let catalog: Value = serde_json::from_slice(&output).unwrap();
    let statuses = &catalog["rules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["kind"] == "forbidden_dependency")
        .unwrap()["status"];
    let mut contract = json!([{
        "id": "BOUNDARY", "kind": "forbidden_dependency", "source": "shop.a",
        "target": "shop.b", "include_type_checking": true,
        "rationale": "Keep the boundary.", "provenance": ["README.md"],
        "decided_by": "architect"
    }]);
    let load = |rules: &Value| {
        let mut root = archkeel_contract::testing::node("shop");
        root["rules"] = rules.clone();
        crate::contract::load(nodes_of(&[("", root)])).unwrap()
    };
    let import = load(&contract);
    contract[0]["target_symbol"] = json!("item");
    let symbol = load(&contract);

    assert_eq!(statuses["typescript"], "without_target_symbol");
    assert_eq!(catalog["contract_limits"]["typescript"], json!([]));
    let ts_refused =
        Capability::requirements(Language::TypeScript, &[&symbol.root], "").unwrap_err();
    assert!(ts_refused.contains("BOUNDARY"), "{ts_refused}");
    assert!(
        Capability::requirements(Language::TypeScript, &[&import.root], "")
            .unwrap()
            .is_empty()
    );

    assert_eq!(statuses["dart"], "without_target_symbol");
    assert_eq!(
        catalog["contract_limits"]["dart"],
        json!(["symbol_ports_refused", "symbol_uml_refused"])
    );
    let refused = Capability::requirements(Language::Dart, &[&symbol.root], "").unwrap_err();
    assert!(refused.contains("BOUNDARY"), "{refused}");
    assert!(
        Capability::requirements(Language::Dart, &[&import.root], "")
            .unwrap()
            .is_empty()
    );
    assert_eq!(statuses["rust"], "compiler_facts_required");
    assert_eq!(
        catalog["contract_limits"]["rust"],
        json!(["symbol_uml_refused", "uml_imports_require_compiler_facts"])
    );
    let required = Capability::requirements(Language::Rust, &[&import.root], "").unwrap();
    assert!(
        required.iter().any(|label| label.contains("BOUNDARY")),
        "{required:?}"
    );

    let mut text = Vec::new();
    write(true, &mut text).unwrap();
    let text = String::from_utf8(text).unwrap();
    let row = text
        .lines()
        .find(|line| line.contains("forbidden_dependency"))
        .unwrap();
    for condition in [
        "typescript without target_symbol",
        "dart without target_symbol",
        "rust with compiler facts configured",
    ] {
        assert!(row.contains(condition), "{row}");
    }
}

#[test]
fn compiler_requirements_keep_contract_order() {
    let contract = |id| {
        let mut root = archkeel_contract::testing::node("shop");
        root["rules"] = json!([{
            "id": id, "kind": "forbidden_dependency", "source": "shop.a",
            "target": "shop.b", "include_type_checking": true,
            "rationale": "Keep the boundary.", "provenance": ["README.md"],
            "decided_by": "architect"
        }]);
        crate::contract::load(nodes_of(&[("", root)])).unwrap()
    };
    let root = contract("ROOT");
    let second = contract("SECOND");
    let requirements =
        Capability::requirements(Language::Rust, &[&root.root, &second.root], "").unwrap();
    assert_eq!(requirements.len(), 2);
    assert!(requirements[0].contains("ROOT"));
    assert!(requirements[1].contains("SECOND"));
}
