// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// The Explorer payload and its gap messages.

use super::*;

// E5 (#1451): every Explorer payload has an atlas, so the Explorer has no other branch. The one
// maker of the payload is `atlas::payload`; a frame without a topology has no Explorer at all.
#[test]
fn every_explorer_payload_has_an_atlas() {
    let frames = [
        json!({"status": "PASS", "topology": components(3, &[(0, 1)])}),
        json!({"status": "FAIL", "topology": components(13, &[(0, 1), (1, 2)])}),
        json!({"status": "UNKNOWN", "topology": components(2, &[])}),
    ];
    for frame in &frames {
        let data = payload(&document(frame));
        assert!(data["atlas"]["levels"]
            .as_array()
            .is_some_and(|l| !l.is_empty()));
        assert!(data["navigation"].get("module_ids").is_none());
    }
    let page = document(&json!({"status": "PASS"}));
    assert!(!page.contains("id=\"flow-data\""));
}

#[test]
fn explorer_preserves_complete_gap_messages_and_their_record_counts() {
    let frame = json!({
        "status": "UNKNOWN", "topology": components(2, &[]),
        "collection_gaps": [
            {"kind": "collection_gap", "reason": "The macro schemars::JsonSchema: not read",
             "subjects": ["m.a"], "evidence": ["e1"]},
            {"kind": "collection_gap", "reason": "The macro schemars::JsonSchema: not read",
             "subjects": ["m.b"], "evidence": []},
            {"kind": "collection_gap", "reason": "The macro schemars::Other: not read",
             "subjects": ["m.c"], "evidence": []}
        ],
        "locations": {"e1": {"path": "src/a.rs", "line": 42}}
        , "rules": {"A": ["complete_assignment", "UNKNOWN"], "B": ["complete_requires", "UNKNOWN"]},
        "explain": {"holds": {"rules": {"A": {"kind": "coverage_gaps", "total": 1},
                                         "B": {"kind": "coverage_gaps", "total": 1}}}}
    });
    let data = payload(&document(&frame));
    let atlas = &data["atlas"];
    assert_eq!(atlas["unknown_count"], 3);
    assert_eq!(atlas["gap_messages_complete"], true);
    assert_eq!(atlas["whole_scan_holds"], json!([{"gaps": 1, "rules": 2}]));
    let rows = atlas["unknowns"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    let first = rows.iter().find(|row| row["count"] == 2).unwrap();
    assert_eq!(first["reason"], "The macro schemars::JsonSchema: not read");
    assert_eq!(first["example"], "src/a.rs:42");
    assert!(atlas["architecture_href"].is_null());
}

#[test]
fn the_page_marks_the_gap_file_without_exposing_script_closers() {
    let frame = json!({
        "status": "UNKNOWN", "topology": components(2, &[]),
        "collection_gaps": [{"kind": "collection_gap", "reason": "</script><script>alert(1)</script>"}]
    });
    let page = document(&frame);
    assert!(page.contains("id=\"gap-records-file\""));
    assert!(!page.contains("id=\"run-frame-data\""));
    assert!(!page.contains("</script><script>alert(1)</script>"));
}

#[test]
fn a_frame_without_gap_records_names_no_file() {
    let frame = json!({"status": "UNKNOWN", "topology": components(2, &[])});
    assert!(!document(&frame).contains("id=\"gap-records-file\""));
}

// The Explorer names the result of the run in the words of its verdict (AD-764), not the 4.0.1
// "observation", which only said that a list of the topology was cut by its budget.
#[test]
fn the_explorer_names_the_result_of_the_run_and_no_observation() {
    let premised = json!({"status": "PASS", "topology": components(2, &[]),
        "rules": {"R": ["unused_public", "PASS"]},
        "premises": {"R": [{"kind": "external_user", "subject": "m.f"}]}});
    let plain = json!({"status": "PASS", "topology": components(2, &[])});
    let open = json!({"status": "UNKNOWN", "topology": components(2, &[])});
    for (frame, result) in [
        (premised, "PASS under 1 stated external user"),
        (plain, "PASS"),
        (open, "UNKNOWN"),
    ] {
        let data = payload(&document(&frame));
        assert_eq!(data["atlas"]["result"], result);
        assert!(data["atlas"].get("observation_complete").is_none());
    }
}

// The page budget (#880): a declared boundary permission is one row for each `requires`, with
// its rationale once in the reference table, and a module row holds no field that is the same for
// each module. `report-scene.js` restores the full rows; the page shows the same.
#[test]
fn the_payload_writes_each_repeated_value_once() {
    let mut topology = components(2, &[(0, 1)]);
    topology["requires"] = json!([{"source": "COMP-0", "target": "COMP-1", "imports": 2,
        "rationale": "Read the typed rows.", "through": ["m1.a", "m1.b"]},
        {"source": "COMP-1", "target": "COMP-0", "imports": 0, "rationale": "No port.", "through": []}]);
    let data = payload(&document(&json!({"status": "PASS", "topology": topology})));
    let rows = data["boundary_permissions"]["requires"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    let refs = &data["atlas"]["reference_ids"];
    let rationale = rows[0][2].as_u64().unwrap() as usize;
    assert_eq!(
        (&rows[0][0], &rows[0][1], &refs[rationale], &rows[0][3]),
        (
            &json!("COMP-0"),
            &json!("COMP-1"),
            &json!("Read the typed rows."),
            &json!(["m1.a", "m1.b"])
        )
    );
    assert!(data["boundary_permissions"].get("declared").is_none());
    let module = &data["atlas"]["modules"][0];
    for repeated in ["name", "rank", "evidence_ids", "symbol_coverage", "symbols"] {
        assert!(module.get(repeated).is_none(), "{repeated}");
    }
    let edge = &data["atlas"]["components"][0]["requires"][0];
    assert!(edge.get("id").is_none() && edge.get("decided_by").is_none());
}
