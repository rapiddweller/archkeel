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
    use RuleKind::*;
    use RuleSupport::{
        CompilerFactsRequired as C, Decided as D, DirectModuleImportsOnly as I, Refused as R,
        WithoutTargetSymbol as W,
    };
    // Independent snapshot of main e52989a0. Java direct imports are the only delta.
    let languages = [
        Language::Python,
        Language::Dart,
        Language::TypeScript,
        Language::Rust,
        Language::Java,
        Language::Kotlin,
    ];
    #[rustfmt::skip]
    let expected = [
        (Limit,                   [D,D,D,D,D,D]),
        (ForbiddenDependency,     [D,W,W,C,I,R]),
        (ForbiddenConstruct,      [D,R,R,R,R,R]),
        (ExternalDependencyScope,[D,D,D,C,R,R]),
        (CompleteAssignment,      [D,D,D,D,R,R]),
        (RootLayout,              [D,D,D,D,R,R]),
        (CompleteExternalScope,   [D,D,D,C,R,R]),
        (CompleteRequires,        [D,D,D,C,R,R]),
        (LayerOrder,              [D,D,D,D,R,R]),
        (NoComponentCycles,       [D,D,D,C,R,R]),
        (InterfaceBoundary,       [D,D,D,C,R,R]),
        (SiblingIsolation,        [D,D,D,C,R,R]),
        (UnusedPublic,            [D,R,D,C,R,R]),
        (SignatureConformity,     [D,D,D,C,R,R]),
    ];
    let catalog = Catalog::new();
    assert_eq!(catalog.languages.len(), languages.len());
    assert_eq!(catalog.rules.len(), expected.len());
    for (profile, builtin) in languages.into_iter().zip([D, D, D, D, R, R]) {
        let name = profile.as_str();
        assert!(catalog.languages.contains(&name));
        assert!(catalog.contract_limits.contains_key(name));
        for entry in &catalog.built_in {
            assert!(entry.status.get(name) == Some(&builtin));
        }
    }
    for (kind, row) in expected {
        let entry = catalog.rules.iter().find(|r| r.form.kind == kind).unwrap();
        for (profile, want) in languages.into_iter().zip(row) {
            assert!(
                entry.status.get(profile.as_str()) == Some(&want),
                "{profile:?} {kind:?}"
            );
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

    for profile in [Language::Kotlin] {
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
    for profile in [Language::Java, Language::Kotlin] {
        Capability::validate_support(profile, &[&inventory.root], "").unwrap();
        Capability::validate_support(profile, &[&limited.root], "").unwrap();
        let why = Capability::validate_support(profile, &[&signatures.root], "").unwrap_err();
        assert!(why.contains("SIGNATURE"), "{why}");
    }
}
