// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::super::collection_frame::locations;
use super::{Answered, RunMode, RunStop};
use archkeel_facts::identity::evidence_id;

#[test]
fn a_failed_verification_has_no_current_verdict_in_its_frame() {
    let failed = Answered::stopped_scan(
        RunStop::Failed {
            reason: "the system join rejected duplicate rules".to_owned(),
        },
        RunMode::Verification,
    )
    .unwrap();
    assert_eq!(failed.frame.json()["mode"], "verification");
    assert_eq!(failed.frame.json()["outcome"], "failed");
    assert!(failed.frame.json().get("status").is_none());
    assert!(failed.frame.json().get("contract_digest").is_none());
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
