// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::super::collection_frame::locations;
use super::{Answered, RunMode, RunStop};
use archkeel_facts::identity::evidence_id;

#[test]
fn a_failed_verification_has_no_current_verdict_in_its_frame_or_page() {
    let failed = Answered::stopped_scan(
        RunStop::Failed {
            reason: "the system join rejected duplicate rules".to_owned(),
        },
        RunMode::Verification,
        true,
    )
    .unwrap();
    assert_eq!(failed.frame["mode"], "verification");
    assert_eq!(failed.frame["outcome"], "failed");
    assert!(failed.frame.get("status").is_none());
    assert!(failed.frame.get("contract_digest").is_none());
    let page = failed.html.unwrap();
    assert_eq!(page.status, None);
    assert!(page
        .document
        .contains("the system join rejected duplicate rules"));
}

#[test]
fn a_contract_location_has_the_citation_and_line_of_its_settings() {
    for (bytes, line) in [(b"{}\n".as_slice(), 1), (b"\n{}\n".as_slice(), 0)] {
        let settings = archkeel_model::Settings::new(String::new(), String::new(), Vec::new())
            .with_contract_source("contract.json", bytes);
        let found = locations(None, "contract.json", bytes, &settings);
        let cite = evidence_id("contract.json", line, line, 0);
        assert_eq!(found[&cite].path, "contract.json");
        assert_eq!(found[&cite].line, line);
        assert!(locations(None, "elsewhere.json", bytes, &settings).is_empty());
        assert!(locations(None, "contract.json", b"[]", &settings).is_empty());
    }
}
