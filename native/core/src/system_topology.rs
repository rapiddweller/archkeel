// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Check that page rendering does not change the published frame.

#[test]
fn rendering_leaves_a_tagged_part_topology_unchanged() {
    let value = serde_json::json!({
        "status": "PASS",
        "topology": {"components": [{"id": "COMP-A", "name": "A", "part": "a"}]}
    });
    let frame = value.as_object().unwrap();
    let before = frame.clone();
    let page = archkeel_report::page(frame);
    assert_eq!(*frame, before);
    assert!(page.document.contains("COMP-A") || page.document.contains(">A<"));
}
