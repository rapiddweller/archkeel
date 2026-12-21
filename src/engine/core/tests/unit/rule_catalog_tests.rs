// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use crate::capability::Capability;
use crate::engine::tests::nodes_of;
use archkeel_facts::language::Language;
use archkeel_runner::{evidence, Evidence};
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
        let inventory_only = evidence(profile) == [Evidence::Inventory];
        for entry in &catalog.rules {
            let expected = match (!inventory_only, entry.form.kind) {
                (true, kind) => Capability::rule_support(profile, kind),
                (false, RuleKind::Limit) => RuleSupport::Decided,
                (false, _) => RuleSupport::Refused,
            };
            assert!(
                entry.status.get(name) == Some(&expected),
                "{name}: {:?}",
                entry.form.kind
            );
        }
        let expected = if evidence(profile).contains(&Evidence::Windows) {
            RuleSupport::Decided
        } else {
            RuleSupport::Refused
        };
        for entry in &catalog.built_in {
            assert!(entry.status.get(name) == Some(&expected));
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
        Capability::validate_support(Language::TypeScript, &[&symbol.root], "").unwrap_err();
    assert!(ts_refused.contains("BOUNDARY"), "{ts_refused}");
    Capability::validate_support(Language::TypeScript, &[&import.root], "").unwrap();

    assert_eq!(statuses["dart"], "without_target_symbol");
    assert_eq!(
        catalog["contract_limits"]["dart"],
        json!(["symbol_ports_refused", "symbol_uml_refused"])
    );
    let refused = Capability::validate_support(Language::Dart, &[&symbol.root], "").unwrap_err();
    assert!(refused.contains("BOUNDARY"), "{refused}");
    Capability::validate_support(Language::Dart, &[&import.root], "").unwrap();
    assert_eq!(statuses["rust"], "compiler_facts_required");
    assert_eq!(
        catalog["contract_limits"]["rust"],
        json!(["symbol_uml_refused", "uml_imports_require_compiler_facts"])
    );
    Capability::validate_support(Language::Rust, &[&import.root], "").unwrap();

    for profile in Language::ALL
        .into_iter()
        .filter(|&p| evidence(p) == [Evidence::Inventory])
    {
        assert_eq!(statuses[profile.as_str()], "refused");
        for unsupported in [&import.root, &symbol.root] {
            let why = Capability::validate_support(profile, &[unsupported], "shop").unwrap_err();
            assert!(why.contains("BOUNDARY"), "{why}");
        }
    }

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
fn syntax_only_profiles_allow_inventory_and_file_limits_but_refuse_signature_checks() {
    let mut root = archkeel_contract::testing::node("shop");
    let inventory = crate::contract::load(nodes_of(&[("", root.clone())])).unwrap();
    root["rules"] = json!([{
        "id": "SIZE", "kind": "limit", "source": {"include": ["**/*"]},
        "metric": "physical_lines", "unit": "file", "max": 500,
        "rationale": "Keep files short.", "provenance": ["README.md"], "decided_by": "architect"
    }]);
    let limited = crate::contract::load(nodes_of(&[("", root.clone())])).unwrap();
    root["rules"] = json!([{
        "id": "SIGNATURE", "kind": "signature_conformity", "rationale": "Check declarations.",
        "provenance": ["README.md"], "decided_by": "architect"
    }]);
    let signatures = crate::contract::load(nodes_of(&[("", root)])).unwrap();
    for profile in Language::ALL
        .into_iter()
        .filter(|&p| evidence(p) == [Evidence::Inventory])
    {
        Capability::validate_support(profile, &[&inventory.root], "").unwrap();
        Capability::validate_support(profile, &[&limited.root], "").unwrap();
        let why = Capability::validate_support(profile, &[&signatures.root], "").unwrap_err();
        assert!(why.contains("SIGNATURE"), "{why}");
    }
}
