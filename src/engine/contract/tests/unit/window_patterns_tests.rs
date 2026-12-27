// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

#[test]
fn runtime_labels_preserve_approval_words_and_keep_the_wire_alias_out() {
    use super::{RuntimeSiteKind, WindowKind};
    use serde_json::{from_value, json, to_value};

    for word in [
        "dynamic_import",
        "python_runtime",
        "typescript_runtime",
        "dart_mirror",
        "dart_isolate",
        "rust_dispatch",
        "python_import_system",
        "python_writer",
        "typescript_outside_script",
    ] {
        let measured = from_value::<RuntimeSiteKind>(json!(word)).unwrap();
        assert_eq!(to_value(WindowKind::from(measured)).unwrap(), word);
    }
    let legacy = json!("type_script_outside_script");
    let measured = from_value::<RuntimeSiteKind>(legacy.clone()).unwrap();
    assert_eq!(
        WindowKind::from(measured),
        WindowKind::TypescriptOutsideScript
    );
    assert!(from_value::<WindowKind>(legacy).is_err());
}

mod refused_patterns {
    #[test]
    fn legacy_file_approval_is_refused() {
        let contract = serde_json::json!({
            "schema_version": "3.25.0", "components": [], "rules": [],
            "declarations": {"window_approvals": [{"path": "outside/boot.js"}]}
        });
        let error = crate::contract::read_rules_and_declarations(contract.to_string().as_bytes())
            .expect_err("legacy file approvals must be refused");
        assert!(
            error.message.contains("window_approvals are retired"),
            "{}",
            error.message
        );
    }

    fn refused(kind: &str, message: &str) {
        let contract = serde_json::json!({
            "schema_version": "3.25.0", "components": [], "rules": [],
            "declarations": {"window_patterns": [{
                "id": "P1", "premise_id": "CLAIM-1", "window_kind": kind,
                "bound": {"modules": ["app.code"]},
                "members": [{"module": "app.code", "path": "src/code", "anchor": "1".repeat(64),
                    "witness": "2".repeat(64)}],
                "decided_by": "agent", "authored_by": "agent", "approved_by": "lead",
                "rationale": "The reviewed scope limits the effect.", "entry_digest": "0".repeat(64)
            }]}
        });
        let error = crate::contract::read_rules_and_declarations(contract.to_string().as_bytes())
            .expect_err("the contract must be refused");
        assert!(error.message.contains(message), "{}", error.message);
    }

    macro_rules! case {
        ($name:ident, $kind:literal, $message:literal) => {
            #[test]
            fn $name() {
                refused($kind, $message);
            }
        };
    }

    case!(legacy_rust, "rust_dispatch", "unknown field `bound`");

    #[test]
    fn rust_signature_without_an_operation_is_refused() {
        let contract = serde_json::json!({
            "schema_version": "3.25.0", "components": [], "rules": [],
            "declarations": {"window_patterns": [{
                "id": "P1", "premise_id": "P1", "window_kind": "rust_dispatch",
                "site": {
                    "path": "src/code.rs", "caller": "app::run",
                    "witness": {"rust_dispatch": {"operations": [{"kind": "fn_pointer", "signature": "fn()"}]}}
                },
                "decided_by": "agent", "authored_by": "agent", "approved_by": "reviewer",
                "rationale": "Review this call.", "entry_digest": "0".repeat(64)
            }]}
        });
        let error = crate::contract::read_rules_and_declarations(contract.to_string().as_bytes())
            .expect_err("a signature without an operation cannot be approved");
        assert!(
            error.message.contains("unknown variant `rust_dispatch`"),
            "{}",
            error.message
        );
    }
}

#[test]
fn two_patterns_cannot_approve_the_same_typed_site() {
    use serde_json::json;

    let pattern = json!({
        "id": "P1", "premise_id": "P", "window_kind": "python_import_system",
        "site": {
            "path": "tools/run.py", "caller": "run",
            "witness": {"exact_operation": {"anchor": "1".repeat(64), "digest": "2".repeat(64)}}
        },
        "decided_by": "agent", "authored_by": "agent", "approved_by": "reviewer",
        "rationale": "Review this operation.", "entry_digest": "0".repeat(64)
    });
    let mut second = pattern.clone();
    second["id"] = json!("P2");
    let contract = json!({
        "schema_version": "3.25.0", "components": [], "rules": [],
        "declarations": {"window_patterns": [pattern, second]}
    });
    assert!(crate::contract::read_rules_and_declarations(contract.to_string().as_bytes()).is_err());
}
