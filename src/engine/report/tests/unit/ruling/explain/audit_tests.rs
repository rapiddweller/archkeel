// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

fn written_site(cause: Option<UnresolvedCause>, id: Option<&str>) -> HeldImport {
    HeldImport {
        gap: archkeel_model::InterfaceGap::UnreadBinding,
        source: "app.a".to_owned(),
        target: "app.b".to_owned(),
        name: Some("T".to_owned()),
        cause: None,
        written_cause: cause,
        site_id: id.map(str::to_owned),
        evidence: vec!["EVD-1".to_owned()],
    }
}

#[test]
fn written_cause_does_not_invent_compiler_attribution() {
    for (cause, expected) in [
        (None, "cause_not_recorded"),
        (
            Some(UnresolvedCause::MissingCompilerBinding),
            "missing_compiler_binding",
        ),
    ] {
        let row = BlockerRow {
            blocker: BlockerKind::written(&written_site(cause, Some("site"))),
            rules: vec!["R".to_owned()],
        };
        let json = serde_json::to_value(row).unwrap();
        assert_eq!(json["kind"], "written_site");
        assert_eq!(json["written_cause"], expected);
        assert_eq!(json["source"], "app.a");
        assert_eq!(json["name"], "T");
        assert_eq!(json["evidence"], serde_json::json!(["EVD-1"]));
        assert_eq!(json["id"], "site");
        assert_eq!(json["rules"], serde_json::json!(["R"]));
    }
}

#[test]
fn shared_written_site_across_two_rules_emits_one_blocker_row_with_sorted_rules() {
    let reason = Reason::from(Cause::WrittenSites(vec![written_site(
        Some(UnresolvedCause::MissingCompilerBinding),
        Some("site"),
    )]));
    let causes = BTreeMap::from([("R2".to_owned(), reason.clone()), ("R1".to_owned(), reason)]);
    let rows = collect_blockers(&[], &[], &causes, &BTreeMap::new());
    assert_eq!(rows.len(), 1);
    let json = serde_json::to_value(&rows[0]).unwrap();
    assert_eq!(json["kind"], "written_site");
    assert_eq!(json["rules"], serde_json::json!(["R1", "R2"]));
    assert_eq!(json["evidence"], serde_json::json!(["EVD-1"]));
}

#[test]
fn join_blockers_deduplicates_shared_rows_and_sorts_rules() {
    let left = vec![BlockerRow {
        blocker: BlockerKind::written(&written_site(
            Some(UnresolvedCause::MissingCompilerBinding),
            Some("site"),
        )),
        rules: vec!["R2".to_owned()],
    }];
    let right = vec![BlockerRow {
        blocker: BlockerKind::written(&written_site(
            Some(UnresolvedCause::MissingCompilerBinding),
            Some("site"),
        )),
        rules: vec!["R1".to_owned(), "R2".to_owned()],
    }];
    let mut joined = left;
    join_blockers(&mut joined, right);
    assert_eq!(joined.len(), 1);
    assert_eq!(joined[0].rules, vec!["R1".to_owned(), "R2".to_owned()]);
}
