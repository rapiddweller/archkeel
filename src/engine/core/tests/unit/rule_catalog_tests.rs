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
fn rule_support_matches_the_public_catalog() {
    use RuleSupport::{
        CompilerFactsRequired as Compiler, Decided as Yes, DirectModuleImportsOnly as Direct,
        Refused as No, WithoutTargetSymbol as Modules,
    };

    // CLI baseline e52989a0, plus direct Java imports. Independent of admission.
    let languages = ["python", "dart", "typescript", "rust", "java", "kotlin"];
    let inventory = [Yes, Yes, Yes, Yes, No, No];
    let graph = [Yes, Yes, Yes, Compiler, Direct, No];
    let symbols = [Yes, Yes, Yes, Compiler, No, No];
    let expected = [
        (RuleKind::Limit, [Yes; 6]),
        (
            RuleKind::ForbiddenDependency,
            [Yes, Modules, Modules, Yes, Direct, No],
        ),
        (RuleKind::ForbiddenConstruct, [Yes, No, No, No, No, No]),
        (RuleKind::ExternalDependencyScope, inventory),
        (RuleKind::CompleteAssignment, inventory),
        (RuleKind::RootLayout, inventory),
        (RuleKind::CompleteExternalScope, inventory),
        (RuleKind::CompleteRequires, graph),
        (RuleKind::LayerOrder, inventory),
        (RuleKind::NoComponentCycles, graph),
        (RuleKind::InterfaceBoundary, graph),
        (RuleKind::SiblingIsolation, graph),
        (RuleKind::UnusedPublic, [Yes, No, Yes, Compiler, No, No]),
        (RuleKind::SignatureConformity, symbols),
    ];
    let catalog = Catalog::new();
    assert_eq!(catalog.languages, languages);
    assert_eq!(catalog.rules.len(), expected.len());
    for (kind, row) in expected {
        let entry = catalog.rules.iter().find(|r| r.form.kind == kind).unwrap();
        assert_eq!(entry.status.len(), languages.len());
        for (language, support) in languages.into_iter().zip(row) {
            assert!(entry.status[language] == support, "{language} {kind:?}");
        }
    }
    for (language, support) in languages.into_iter().zip(inventory) {
        assert!(catalog.contract_limits.contains_key(language));
        for entry in &catalog.built_in {
            assert!(
                entry.status[language] == support,
                "{language} {}",
                entry.kind
            );
        }
    }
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
    // A written Rust import names the symbol even when compiler bindings are absent.
    assert_eq!(
        Language::Rust.imports(),
        archkeel_facts::language::ImportEvidence::Symbols
    );
    assert_eq!(statuses["rust"], "decided");
    assert_eq!(
        catalog["contract_limits"]["rust"],
        json!(["symbol_uml_refused", "uml_imports_require_compiler_facts"])
    );
    Capability::validate_support(Language::Rust, &[&import.root], "").unwrap();

    assert_eq!(statuses["java"], "direct_module_imports_only");
    Capability::validate_support(Language::Java, &[&import.root], "shop").unwrap();
    let why = Capability::validate_support(Language::Java, &[&symbol.root], "shop").unwrap_err();
    assert!(why.contains("BOUNDARY"), "{why}");
    assert_eq!(statuses["kotlin"], "refused");
    for unsupported in [&import.root, &symbol.root] {
        let why =
            Capability::validate_support(Language::Kotlin, &[unsupported], "shop").unwrap_err();
        assert!(why.contains("BOUNDARY"), "{why}");
    }
}

#[test]
fn text_catalog_states_the_dependency_conditions() {
    let mut text = Vec::new();
    write(true, &mut text).unwrap();
    let text = String::from_utf8(text).unwrap();
    for (kind, condition) in [
        ("forbidden_dependency", "typescript without target_symbol"),
        ("forbidden_dependency", "dart without target_symbol"),
        ("forbidden_dependency", "java direct module imports only"),
        ("complete_requires", "rust PASS only with compiler facts"),
    ] {
        let mut rows = text.lines().filter(|line| line.contains(kind));
        let row = rows.next().unwrap();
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
