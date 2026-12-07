// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The mapping of each typed writer error to the answer of the Core. The writer tests reach the typed errors
//! (the injection hook of the store, a store that fails after a write); this reaches the Core's own mapping.

use archkeel_contract::{Receipt, WriteError};
use serde_json::{json, Value};

use super::result_of;

fn answer(outcome: Result<Receipt, WriteError>) -> Value {
    serde_json::to_value(result_of(outcome)).unwrap()
}

#[test]
fn a_refusal_means_that_nothing_was_written() {
    let stale = answer(Err(WriteError::Stale {
        expected: "a".into(),
        current: Some("b".into()),
    }));
    assert_eq!(
        (&stale["outcome"], &stale["cause"], &stale["revision"]),
        (&json!("refused"), &json!("stale"), &json!("b"))
    );
    assert!(
        !stale["message"].as_str().unwrap().contains('b'),
        "the revision is a field, not prose: {stale}"
    );
    let unknown = answer(Err(WriteError::Stale {
        expected: "a".into(),
        current: None,
    }));
    assert!(unknown.get("revision").is_none(), "{unknown}");
    for (error, kind) in [
        (WriteError::Invalid("x".into()), "invalid"),
        (WriteError::Unsafe("x".into()), "unsafe"),
        (WriteError::Store("x".into()), "store"),
        (WriteError::Exists("x".into()), "exists"),
    ] {
        let found = answer(Err(error));
        assert_eq!(
            (&found["outcome"], &found["cause"], &found["files"]),
            (&json!("refused"), &json!(kind), &json!([]))
        );
    }
}

#[test]
fn a_write_that_may_have_happened_is_never_a_refusal() {
    for (error, kind) in [
        (
            WriteError::UnsafeAfterWrite {
                file: "eval/.archkeel.json".into(),
                message: "moved".into(),
            },
            "unsafe",
        ),
        (
            WriteError::StoreAfterWrite {
                file: "eval/.archkeel.json".into(),
                message: "WAS written".into(),
            },
            "store",
        ),
    ] {
        let found = answer(Err(error));
        assert_eq!(found["outcome"], "failed_after_write", "{found}");
        assert_eq!(found["cause"], kind);
        assert_eq!(found["files"], json!(["eval/.archkeel.json"]));
        assert!(found["message"]
            .as_str()
            .unwrap()
            .contains("read the current revision before retrying"));
    }
}

#[test]
fn an_applied_edit_names_its_revision_and_file() {
    let found = answer(Ok(Receipt {
        revision: "r".into(),
        files: vec!["a".into()],
    }));
    assert_eq!(
        (&found["outcome"], &found["revision"], &found["files"]),
        (&json!("applied"), &json!("r"), &json!(["a"]))
    );
}

#[test]
fn a_request_that_is_not_executed_is_could_not_run() {
    let found = serde_json::to_value(super::could_not_run("not an edit request")).unwrap();
    assert_eq!(
        (&found["outcome"], &found["cause"]),
        (&json!("could_not_run"), &json!("invalid"))
    );
    assert_eq!(found["files"], json!([]));
    assert_eq!(found["schema_version"], "archkeel-core-edit-2");
}
