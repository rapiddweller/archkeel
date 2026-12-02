// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The contract form of a user-code site (#2239, AD-1620): the shape and the premise.

use crate::contract::parse_file;
use crate::document::Contract;
use crate::premises::PremiseName;

const PREMISE: &str = r#"{"id": "P-USER", "name": "user_code_outside_product",
    "rationale": "The expression text is user input.", "provenance": ["d.md"]}"#;

fn record(extra: &str) -> String {
    format!(
        r#"{{"id": "U-1", "module": "p.a", "trojan_horse": "eval", "line": 3, "changes": [],
        "user_code": true, "rationale": "The text is user input.", "provenance": ["d.md"]{extra}}}"#
    )
}

fn contract(version: &str, reach: &str, premises: &str) -> String {
    format!(
        r#"{{"schema_version": "{version}", "components": [], "rules": [],
        "declarations": {{"trojan_horse_reach": [{reach}], "premises": [{premises}]}}}}"#
    )
}

fn read(text: &str) -> Result<Contract, String> {
    parse_file(text.as_bytes()).map_err(|error| error.message)
}

#[test]
fn legacy_partial_approval_is_refused_with_a_migration_hint() {
    let contract = include_str!("../tests/fixtures/py-partial-approval/architecture-contract.json");
    let error = read(contract)
        .err()
        .expect("legacy approval must be refused");
    assert!(
        error.contains("trojan_horse_reach approvals are retired"),
        "{error}"
    );
    assert!(error.contains("window_patterns"), "{error}");
    let mut value: serde_json::Value = serde_json::from_str(contract).expect("fixture is JSON");
    let entry = value["declarations"]["trojan_horse_reach"][0]
        .as_object_mut()
        .expect("reach entry");
    let fields = [
        "authored_by",
        "decided_by",
        "approved_by",
        "premise_id",
        "path",
        "entry_digest",
    ];
    let removed: Vec<_> = fields
        .iter()
        .map(|field| entry.remove(*field).expect("approval field"))
        .collect();
    read(&value.to_string()).expect("plain reach remains valid");
    for (field, original) in fields.into_iter().zip(removed) {
        let mut partial = value.clone();
        partial["declarations"]["trojan_horse_reach"][0][field] = original;
        let error = read(&partial.to_string()).err().expect("partial approval");
        assert!(
            error.contains("trojan_horse_reach approvals are retired"),
            "{field}: {error}"
        );
    }
}

#[test]
fn a_user_code_record_with_its_premise_parses_and_keeps_the_flag() -> Result<(), String> {
    for form in ["eval", "exec", "compile"] {
        let reach = record("").replace("\"eval\"", &format!("\"{form}\""));
        let parsed = read(&contract("3.23.0", &reach, PREMISE))?;
        let declarations = parsed.declarations().as_ref().ok_or("declarations")?;
        let [item] = declarations.trojan_horse_reach().as_slice() else {
            return Err("one record".to_owned());
        };
        assert!(*item.user_code(), "{form}");
        assert!(item.loads().is_none() && item.changes().is_empty());
        let [premise] = declarations.premises().as_slice() else {
            return Err("one premise".to_owned());
        };
        assert_eq!(*premise.name(), PremiseName::UserCodeOutsideProduct);
        let written = serde_json::to_value(item).map_err(|error| error.to_string())?;
        assert_eq!(written["user_code"], true, "{form}");
    }
    Ok(())
}

#[test]
fn an_ordinary_record_has_no_user_code_flag_and_writes_none() -> Result<(), String> {
    let ordinary = r#"{"id": "D-1", "module": "p.a", "trojan_horse": "eval", "line": 3,
        "loads": [], "changes": [], "rationale": "r", "provenance": ["d.md"]}"#;
    let parsed = read(&contract("3.23.0", ordinary, ""))?;
    let declarations = parsed.declarations().as_ref().ok_or("declarations")?;
    let item = &declarations.trojan_horse_reach()[0];
    assert!(!*item.user_code());
    let written = serde_json::to_value(item).map_err(|error| error.to_string())?;
    assert!(written.get("user_code").is_none());
    Ok(())
}

#[test]
fn each_malformed_user_code_record_is_refused() {
    let site = |from: &str, to: &str| record("").replace(from, to);
    let cases = [
        // The premise must be declared.
        (
            contract("3.23.0", &record(""), ""),
            "requires the premise user_code_outside_product",
        ),
        // A contract older than 3.23.0 knows neither the field nor the premise.
        (contract("3.22.0", &record(""), PREMISE), "3.23.0"),
        // Only the forms that run a text.
        (
            contract("3.23.0", &site("\"eval\"", "\"unpickle\""), PREMISE),
            "eval, exec or compile",
        ),
        (
            contract("3.23.0", &site("\"eval\"", "\"loader\""), PREMISE),
            "eval, exec or compile",
        ),
        // A site named by name or count, not by form.
        (
            contract(
                "3.23.0",
                &record(r#", "name": "eval""#).replace("\"trojan_horse\": \"eval\", ", ""),
                PREMISE,
            ),
            "eval, exec or compile",
        ),
        // User code adds no product edge and changes no product module.
        (
            contract("3.23.0", &record(r#", "loads": ["p.b"]"#), PREMISE),
            "cannot name loads",
        ),
        (
            contract(
                "3.23.0",
                &site("\"changes\": []", "\"changes\": [\"p.c\"]"),
                PREMISE,
            ),
            "empty list",
        ),
        (
            contract("3.23.0", &site("\"changes\": [],", ""), PREMISE),
            "empty list",
        ),
    ];
    for (text, word) in cases {
        let found = read(&text).err().unwrap_or_default();
        assert!(found.contains(word), "{word}: {found}");
    }
}

#[test]
fn the_premise_needs_contract_3_23_and_has_its_own_words() {
    let old = read(&contract("3.22.0", "", PREMISE))
        .err()
        .unwrap_or_default();
    assert!(
        old.contains("requires contract schema_version 3.23.0"),
        "{old}"
    );
    let words = crate::assumption_words(PremiseName::UserCodeOutsideProduct);
    assert!(words.contains("user input") && words.contains("no product edge"));
}
