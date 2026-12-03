// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::parse_file as parse;
use crate::canonical::{canonical_bytes, canonical_digest};
use crate::error::ErrorKind;
use crate::model::{CycleLevel, SelectorMatch};
use crate::rule::Rule;

const COMPONENT: &str = r#"{"id": "C-A", "label": "a", "packages": ["p.a"],
  "responsibilities": ["Own a."], "forbidden_responsibilities": [], "provenance": ["d.md"],
  "requires": [{"component": "a", "rationale": "Self."}]}"#;

fn contract(version: &str, rules: &str) -> String {
    format!(r#"{{"schema_version": "{version}", "components": [{COMPONENT}], "rules": [{rules}]}}"#)
}

fn rule(kind: &str, extra: &str) -> String {
    format!(
        r#"{{"id": "R", "kind": "{kind}", "rationale": "Why.", "provenance": ["d.md"],
        "decided_by": "architect"{extra}}}"#
    )
}

fn read_contract(text: &str) -> Result<crate::document::Contract, String> {
    parse(text.as_bytes()).map_err(|error| error.message)
}

fn kind_of(text: &str) -> Option<ErrorKind> {
    parse(text.as_bytes()).err().map(|error| error.kind)
}

#[test]
fn a_minimal_contract_parses_and_writes_the_python_canonical_bytes() -> Result<(), String> {
    let text = contract("2.1.0", &rule("complete_requires", ""));
    let parsed = read_contract(&text)?;
    let expected = r#"{
  "schema_version": "2.1.0",
  "components": [
    {
      "id": "C-A",
      "label": "a",
      "packages": [
        "p.a"
      ],
      "responsibilities": [
        "Own a."
      ],
      "forbidden_responsibilities": [],
      "provenance": [
        "d.md"
      ],
      "requires": [
        {
          "component": "a",
          "rationale": "Self.",
          "through": []
        }
      ]
    }
  ],
  "rules": [
    {
      "id": "R",
      "kind": "complete_requires",
      "rationale": "Why.",
      "provenance": [
        "d.md"
      ],
      "decided_by": "architect",
      "include_type_checking": true
    }
  ]
}
"#;
    assert_eq!(String::from_utf8_lossy(&canonical_bytes(&parsed)), expected);
    assert_eq!(parsed.digest.0.len(), 64);
    assert_ne!(parsed.digest, canonical_digest(&parsed));
    Ok(())
}

#[test]
fn a_repeated_key_is_refused_also_inside_a_rule() {
    let text = contract("2.1.0", &rule("complete_requires", r#", "id": "R2""#));
    assert_eq!(kind_of(&text), Some(ErrorKind::DuplicateKey));
}

#[test]
fn any_unknown_or_malformed_version_is_a_version_error() {
    for version in [r#""9.9.9""#, "2", "null"] {
        let text = format!(r#"{{"schema_version": {version}, "components": [], "rules": []}}"#);
        assert_eq!(kind_of(&text), Some(ErrorKind::Version), "{version}");
    }
    let missing_rules = r#"{"schema_version": "9.9.9", "components": []}"#;
    assert_eq!(kind_of(missing_rules), Some(ErrorKind::Invalid));
}

#[test]
fn a_repeated_label_and_an_unknown_requires_label_are_input_errors() {
    let twin = COMPONENT.replace("C-A", "C-B");
    let repeated = format!(
        r#"{{"schema_version": "2.1.0", "components": [{COMPONENT}, {twin}], "rules": []}}"#
    );
    assert_eq!(kind_of(&repeated), Some(ErrorKind::Input));
    let stray = contract("2.1.0", "").replace(r#""component": "a""#, r#""component": "b""#);
    assert_eq!(kind_of(&stray), Some(ErrorKind::Input));
}

#[test]
fn an_earlier_invalid_component_wins_over_a_later_input_error() {
    let broken = COMPONENT.replace(r#""packages": ["p.a"]"#, r#""packages": null"#);
    let text = format!(
        r#"{{"schema_version": "2.1.0", "components": [{broken}, {COMPONENT}], "rules": []}}"#
    );
    assert_eq!(kind_of(&text), Some(ErrorKind::Invalid));
}

#[test]
fn declarations_and_a_python_only_rule_parse() {
    let declared =
        r#"{"schema_version": "2.1.0", "components": [], "rules": [], "declarations": {}}"#;
    assert_eq!(kind_of(declared), None);
    let null =
        r#"{"schema_version": "2.1.0", "components": [], "rules": [], "declarations": null}"#;
    assert_eq!(kind_of(null), None);
    let call_owner = contract(
        "3.7.0",
        &rule("call_owner", r#", "source": "a", "target": "b""#),
    );
    assert_eq!(kind_of(&call_owner), None);
}

#[test]
fn retired_kinds_are_refused_before_rule_fields_and_version_gates() {
    for (kind, hint) in [
        ("allowed_dependency", "requires and public"),
        ("symbol_placement", "declare module ownership"),
        ("boundary_types", "type checker"),
        ("call_owner", "restrict written dependencies"),
        ("forbidden_call_argument", "lint rule"),
        ("protocol_declarations", "lint rule"),
        ("bounded_numeric_operand", "check numeric bounds"),
        ("catalog_argument", "check catalog values"),
        ("catalog_use", "check catalog values"),
        ("source_ownership", "declare module ownership"),
        (
            "forbidden_effect_under_condition",
            "check conditional effects",
        ),
    ] {
        let raw = serde_json::json!({
            "schema_version": "2.1.0", "components": [],
            "rules": [{"kind": kind}]
        });
        let error = crate::parse(raw.to_string().as_bytes()).unwrap_err();
        assert!(error.is_retired(), "{kind}: {error}");
        assert!(error.message.contains(kind), "{error}");
        assert!(error.message.contains(hint), "{error}");
    }
}

#[test]
fn context_roots_are_refused_even_when_empty() {
    for field in ["context_roots", "context_roots_provenance"] {
        for value in ["[]", "null", r#"["src"]"#] {
            let text = format!(
                r#"{{"schema_version":"2.2.0","components":[],"rules":[],"declarations":{{"{field}":{value}}}}}"#
            );
            let error = read_contract(&text).expect_err("retired field must be refused");
            assert!(error.contains(field), "{error}");
            assert!(error.contains("removed in 5.0"), "{error}");
            assert!(error.contains("scan roots"), "{error}");
        }
    }
}

#[test]
fn a_version_gate_refuses_a_python_only_rule_of_an_older_contract() {
    let early = contract(
        "3.6.0",
        &rule("call_owner", r#", "source": "a", "target": "b""#),
    );
    assert_eq!(kind_of(&early), Some(ErrorKind::Invalid));
    let selector = contract(
        "3.3.0",
        &rule("forbidden_dependency", r#", "source_match": "exact""#),
    );
    assert_eq!(kind_of(&selector), Some(ErrorKind::Invalid));
}

#[test]
fn defaults_are_typed_and_left_out_of_the_canonical_bytes() -> Result<(), String> {
    let fields = r#", "source": "p.a", "target": "p.b", "include_type_checking": false"#;
    let text = contract("3.4.0", &rule("forbidden_dependency", fields));
    let parsed = read_contract(&text)?;
    let Some(Rule::ForbiddenDependency(found)) = parsed.rules.first() else {
        return Err(format!("{:?}", parsed.rules));
    };
    assert_eq!(found.source_match, SelectorMatch::Prefix);
    let written = String::from_utf8_lossy(&canonical_bytes(&parsed)).into_owned();
    assert!(!written.contains("source_match"), "{written}");
    let cycles = contract(
        "2.1.0",
        &rule("no_component_cycles", r#", "level": "component""#),
    );
    let parsed = read_contract(&cycles)?;
    let Some(Rule::NoComponentCycles(found)) = parsed.rules.first() else {
        return Err(format!("{:?}", parsed.rules));
    };
    assert_eq!(found.level, CycleLevel::Component);
    assert!(!String::from_utf8_lossy(&canonical_bytes(&parsed)).contains("level"));
    Ok(())
}

#[test]
fn source_symbol_only_needs_the_new_schema_and_a_target_symbol() {
    let sides = r#", "source": "p.a", "target": "p.b", "include_type_checking": true"#;
    let option = r#", "source_symbol_only": true"#;
    let symbol = r#", "target_symbol": "Profile""#;
    for (version, fields, valid) in [
        ("3.18.0", format!("{sides}{symbol}{option}"), false),
        ("3.19.0", format!("{sides}{option}"), false),
        ("3.19.0", format!("{sides}{symbol}{option}"), true),
    ] {
        let text = contract(version, &rule("forbidden_dependency", &fields));
        assert_eq!(read_contract(&text).is_ok(), valid, "{text}");
    }
}

#[test]
fn indirect_needs_the_new_schema_and_a_module_target_without_a_symbol() {
    let sides = r#", "source": "p.a", "target": "p.b", "include_type_checking": true"#;
    let indirect = r#", "indirect": true"#;
    let symbol = r#", "target_symbol": "Profile""#;
    let namespace = r#", "target_kind": "import_namespace""#;
    for (version, fields, valid) in [
        ("3.20.0", format!("{sides}{indirect}"), false),
        ("3.21.0", format!("{sides}{indirect}"), true),
        ("3.21.0", format!("{sides}{symbol}{indirect}"), false),
        ("3.21.0", format!("{sides}{namespace}{indirect}"), false),
        ("3.21.0", format!("{sides}{symbol}"), true),
        ("3.21.0", format!("{sides}, \"indirect\": 1"), false),
    ] {
        let text = contract(version, &rule("forbidden_dependency", &fields));
        assert_eq!(read_contract(&text).is_ok(), valid, "{text}");
    }
}

#[test]
fn python_white_space_and_identifiers_are_read_as_python_reads_them() {
    let blank = contract("2.1.0", &rule("complete_requires", "")).replace("Why.", "\\u001c");
    assert_eq!(kind_of(&blank), Some(ErrorKind::Invalid));
    let symbol = r#", "source": "p.a", "target": "p.b", "include_type_checking": true, "target_symbol": "été""#;
    assert_eq!(
        kind_of(&contract("2.1.0", &rule("forbidden_dependency", symbol))),
        None
    );
}

#[test]
fn a_contract_with_a_mount_needs_its_tree_and_names_the_mount_by_type() -> Result<(), String> {
    use crate::document::ParsedContract;
    let plain = contract("2.1.0", "");
    assert!(matches!(
        super::parse(plain.as_bytes()),
        Ok(ParsedContract::Complete(_))
    ));
    let mounted = plain.replace(
        r#""packages": ["p.a"]"#,
        r#""packages": ["p.a"], "inside": "inner.json""#,
    );
    let Ok(ParsedContract::NeedsTree(tree)) = super::parse(mounted.as_bytes()) else {
        return Err("a mount must need its tree".to_owned());
    };
    let mount = tree.mounts().first().ok_or("one mount")?;
    assert_eq!(
        (mount.component().as_text(), mount.path().as_text()),
        ("C-A", "inner.json")
    );
    Ok(())
}
