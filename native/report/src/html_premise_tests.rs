// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// The premises of the contract on the page (AD-664, #1549): a PASS that rests on one is never a
// bare PASS.

use super::*;

#[test]
fn explorer_receives_the_core_status_words() {
    let frame = json!({"status": "PASS", "topology": components(2, &[])});
    let data = payload(&document(&frame));
    for (name, status) in [
        ("PASS", crate::head::Status::Pass),
        ("CONDITIONAL_PASS", crate::head::Status::ConditionalPass),
        ("FAIL", crate::head::Status::Fail),
        ("UNKNOWN", crate::head::Status::Unknown),
    ] {
        assert_eq!(data["status_words"][name], json!(status));
    }
}

#[test]
fn each_frame_status_is_shown_once_and_conditional_pass_names_its_premise() {
    for (wire, word) in [
        ("PASS", "PASS"),
        ("CONDITIONAL_PASS", "CONDITIONAL PASS"),
        ("UNKNOWN", "UNKNOWN"),
        ("FAIL", "FAIL"),
    ] {
        let mut frame = json!({
            "status": wire, "scope": "complete",
            "rules": {"R": ["root_layout", wire]}
        });
        if wire == "CONDITIONAL_PASS" {
            frame["premises"] = json!({"R": [{"kind": "approved_window", "subject": "P-WINDOW"}]});
            frame["assuming"] = json!("1 approved window");
        }
        let page = document(&frame);
        assert_eq!(page.matches("<h1>Verdict:").count(), 1);
        assert!(
            page.contains(&format!("<h1>Verdict: {word}</h1>")),
            "{page}"
        );
        if wire == "CONDITIONAL_PASS" {
            assert!(page.contains("P-WINDOW"), "{page}");
            assert!(page.contains("1 approved window"), "{page}");
        }
    }
}

#[test]
fn a_failed_run_keeps_the_recorded_results_of_its_premised_rules() {
    let frame = json!({
        "status": "FAIL", "scope": "complete",
        "rules": {
            "CP": ["windows_accepted", "CONDITIONAL_PASS"],
            "PASS": ["unused_public", "PASS"],
            "F": ["root_layout", "FAIL"]
        },
        "premises": {
            "CP": [{"kind": "approved_window", "subject": "P-WINDOW"}],
            "PASS": [{"kind": "external_user", "subject": "app.api:serve"}]
        },
        "assuming": "assumption P-WINDOW and 1 stated external user"
    });
    let page = document(&frame);
    assert!(page.contains("<h1>Verdict: FAIL</h1>"));
    let (_, rules) = page.split_once("PASS UNDER PREMISES</h3>").unwrap();
    let (passed, conditional) = rules
        .split_once("CONDITIONAL PASS UNDER PREMISES</h3>")
        .unwrap();
    assert!(passed.contains("app.api:serve") && !passed.contains("P-WINDOW"));
    assert!(conditional.contains("P-WINDOW"));
}

// #1549: a PASS that holds because of a stated external user reads like one under a trojan horse reach:
// the badge, the title, the note and the list of the rules name the premise and the entry.
#[test]
fn a_page_names_each_pass_under_a_stated_external_user() {
    let frame = json!({"status": "PASS", "scope": "complete",
        "rules": {"U": ["unused_public", "PASS"], "L": ["root_layout", "PASS"]},
        "premises": {"U": [{"kind": "external_user", "subject": "app.api:serve"}]},
        "assuming": "1 stated external user"});
    let page = document(&frame);
    assert!(
        page.contains("PASS under 1 stated external user</span>"),
        "{page}"
    );
    assert!(page.contains("All 2 rules hold; 1 hold under 1 stated external user"));
    assert!(page.contains("PASS under 1 stated external user: 1 rule holds only under"));
    assert!(page.contains("PASS UNDER PREMISES"));
    assert!(page.contains("app.api:serve"));
    let plain = page.split("PASS UNDER PREMISES").next().unwrap_or_default();
    assert!(
        !plain.contains("<span class=\"rp-code\">U</span>"),
        "U is no plain PASS"
    );
    // A run with no stated premise keeps the bare word.
    let bare = document(&json!({"status": "PASS", "scope": "complete",
        "rules": {"L": ["root_layout", "PASS"]}}));
    assert!(!bare.contains("assuming") && bare.contains(">PASS</span>"));
}
