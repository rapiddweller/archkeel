// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn cycle_origin_needs_a_closed_path_with_source_evidence() {
    use crate::EvidenceOrigin;

    let hop = |from: &str, to: &str| CycleStep {
        possible: false,
        from: from.to_owned(),
        to: to.to_owned(),
        from_component: None,
        to_component: None,
        imports: vec![format!("IMP-{from}")],
        evidence: vec![format!("EVD-{from}")],
    };
    let mut cycle = Cyclic {
        id: "VIO-cycle".to_owned(),
        rule: "NO-CYCLES".to_owned(),
        members: vec!["a".to_owned(), "b".to_owned()],
        facts: Vec::new(),
        evidence: Vec::new(),
        edges: None,
        path: vec![hop("a", "b"), hop("b", "a")],
    };
    assert_eq!(cycle.evidence_origin(), EvidenceOrigin::Observed);
    cycle.path[1].possible = true;
    assert_eq!(cycle.evidence_origin(), EvidenceOrigin::Declared);
    cycle.path[1].evidence.clear();
    assert_eq!(cycle.evidence_origin(), EvidenceOrigin::Unspecified);
    cycle.path.pop();
    assert_eq!(cycle.evidence_origin(), EvidenceOrigin::Unspecified);
    cycle.path.clear();
    assert_eq!(cycle.evidence_origin(), EvidenceOrigin::Unspecified);
}
