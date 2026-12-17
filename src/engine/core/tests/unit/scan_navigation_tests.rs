// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A Rust code index navigates with rust-analyzer by default; a verification scan does not
//! (AD-4412). In a unit test the worker is the test binary, so a navigation ends as a named
//! limitation. That is enough to see the selection.

use super::*;

fn source_calls(frame: &Value) -> &Value {
    &frame["coverage"][0]["states"]["source_calls"]
}

#[test]
fn a_rust_code_index_navigates_unless_the_request_turns_it_off() {
    let root = fixture_repository("navigation-default", "P-rust-story");
    let navigated = code_index_frame(&root);
    assert_ne!(source_calls(&navigated), "unsupported", "{navigated}");
    let limitations = &navigated["coverage"][0]["source_call_limitations"];
    if source_calls(&navigated) == "partial" {
        assert!(limitations[0]
            .as_str()
            .is_some_and(|text| text.starts_with("Rust navigation failed: ")
                || text.starts_with("rust-analyzer has no standard library")));
    }
    let mut off = request(&root);
    off["mode"] = json!("discovery");
    off["code_index"] = json!(true);
    off["rust_navigation"] = json!(false);
    let (off, _) = frame(&off);
    assert_eq!(source_calls(&off), "unsupported", "{off}");
    assert!(off["coverage"][0].get("source_call_limitations").is_none());
}

#[test]
fn a_verification_scan_does_not_navigate_and_keeps_its_verdicts() {
    let root = fixture_repository("navigation-verification", "P-rust-story");
    let verification = request(&root);
    let (before, _) = frame(&verification);
    code_index_frame(&root);
    let (after, _) = frame(&verification);
    // The coverage also carries compiler timings, so only its states are compared.
    for field in ["status", "details", "gaps", "collection_gaps"] {
        assert_eq!(before[field], after[field], "{field}");
    }
    assert_eq!(
        before["coverage"][0]["states"],
        after["coverage"][0]["states"]
    );
    assert_ne!(source_calls(&before), "complete", "{before}");
    assert!(before["coverage"][0]
        .get("source_call_limitations")
        .is_none());
    let mut asked = verification.clone();
    asked["rust_navigation"] = json!(true);
    assert!(matches!(
        answer(asked.to_string().as_bytes()),
        Err(crate::refusal::Error::Request(reason)) if reason == "rust_navigation requires code_index"
    ));
}
