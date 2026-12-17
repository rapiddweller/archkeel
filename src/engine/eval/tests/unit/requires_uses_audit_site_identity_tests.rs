// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{AccessDecision, AccessVerdict, UsesAudit};

#[test]
fn synthetic_covered_decision_has_no_site_and_is_not_published() {
    let mut audit = UsesAudit::default();
    let decision = AccessDecision {
        rule: "REQ".to_owned(),
        verdict: AccessVerdict::Covered,
        fact_id: None,
        evidence: vec!["EVD-1".to_owned()],
        source_component: "consumer".to_owned(),
        target_component: "provider".to_owned(),
        observed_binding: Some("pkg:Item".to_owned()),
        contract_declaration: None,
        granted_operation: None,
        reason: None,
        uses_constrained: false,
    };
    audit.push_covered(decision);
    assert!(audit.decisions.is_empty());
}
