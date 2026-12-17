// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn written_cause_does_not_invent_compiler_attribution() {
    let evidence = vec!["EVD-1".to_owned()];
    for (cause, expected) in [
        (None, "cause_not_recorded"),
        (
            Some(UnresolvedCause::MissingCompilerBinding),
            "missing_compiler_binding",
        ),
    ] {
        let row = AuditRow::written("R", "app.a", Some("T"), cause, &evidence, Some("site"));
        let json = serde_json::to_value(row).unwrap();
        assert_eq!(json["written_cause"], expected);
        assert_eq!(json["evidence"], serde_json::json!(["EVD-1"]));
        assert_eq!(json["id"], "site");
    }
}
