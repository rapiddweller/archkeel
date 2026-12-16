// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Isolate member grants across types (#2633) and compiler configurations.

use super::*;

const MEMBERS: [&str; 3] = ["TEXT", "INTEGER", "BINARY"];

#[test]
fn a_build_cannot_supply_another_builds_member() {
    let out = field_access(Proof::OtherConfiguration).unwrap();
    assert_eq!(verdict(&out, "REQ").0, "UNKNOWN");
    let rule = out.iter().find(|r| r.rule() == "REQ").unwrap();
    let decisions = rule.access_decisions();
    assert_eq!(decisions.len(), 2, "{decisions:?}");
    let (covered, held) = (&decisions[0], &decisions[1]);
    assert_eq!(covered.verdict, crate::AccessVerdict::Covered);
    assert_eq!(held.verdict, crate::AccessVerdict::Undecided);
    assert!(held.reason.is_some());
    assert_eq!(covered.fact_id, held.fact_id);
    assert_eq!(covered.observed_binding, held.observed_binding);
    assert_eq!(
        held.observed_binding.as_deref(),
        Some("native.provider.source:Order")
    );
}

fn kind_site(member: &str) -> Site {
    Site {
        source: "native.consumer".into(),
        evidence: format!("EVD-{member}"),
        identity: None,
        target_kind: None,
        other_crate: false,
        used: Use::Operation {
            module: Some("native.provider".into()),
            facade: None,
            name: "ColumnKind".into(),
            owner: Some("ID-Kind".into()),
            member: Some(member.into()),
            field: false,
            callable: format!("HASH-{member}"),
            nominal: true,
            implementation: None,
        },
    }
}

/// The `ColumnKind` members reach the consumer through the signature of `kind_of`. The grant lists
/// `DataSourcePagination` and `ColumnKind` members only when the flags ask for them.
fn kind_access(grant_pagination: bool, grant_kind: bool) -> Vec<crate::Outcome> {
    let mut root = node("sys");
    root["rules"] = json!([rule("REQ", "complete_requires", json!({}))]);
    let mut provider = node("provider");
    provider["types"] = json!([{
        "kind": "record", "name": "DataSourcePagination",
        "binding": "native.provider:DataSourcePagination",
        "fields": [{"name": "skip", "type": "integer"}, {"name": "limit", "type": "integer"}]
    }, {
        "kind": "enumeration", "name": "ColumnKind", "binding": "native.provider:ColumnKind",
        "values": MEMBERS
    }]);
    provider["provides"] = json!([{"id": "api", "operations": [{
        "name": "kind_of", "binding": "native.provider:kind_of",
        "signature": {"parameters": [], "returns": "ColumnKind"}
    }]}]);
    let mut uses = Vec::new();
    if grant_pagination {
        uses.push(json!({"type": "DataSourcePagination", "members": ["skip", "limit"]}));
    }
    if grant_kind {
        uses.push(json!({"type": "ColumnKind", "members": MEMBERS}));
    }
    let mut consumer = node("consumer");
    consumer["requires"] = json!([{
        "component": "provider", "rationale": "Read the kind of a column.",
        "through": ["api.kind_of"]
    }]);
    if !uses.is_empty() {
        consumer["requires"][0]["uses"] = json!(uses);
    }
    let mut reply = order_reply("EVD-entry", true);
    let cfg = &mut reply.facts.written_sites.as_mut().unwrap().configurations[0];
    cfg.bindings.clear();
    cfg.sites.clear();
    cfg.bindings.push(Binding {
        original_identity: None,
        reexport_definition: None,
        identity: "ID-Kind".into(),
        module: "native.provider".into(),
        name: "ColumnKind".into(),
        exposed: true,
    });
    for member in MEMBERS {
        cfg.sites.push(kind_site(member));
        reply.facts.evidence.push(evidence_for(
            &format!("EVD-{member}"),
            "crates/consumer/src/lib.rs",
        ));
    }
    evaluate_reply(root, provider, consumer, reply)
}

/// The sorted `(member, cause)` rows of every violation that names a `ColumnKind` member.
fn kind_rows(out: &[crate::Outcome]) -> Vec<(String, String)> {
    let mut rows: Vec<_> = out
        .iter()
        .flat_map(|outcome| outcome.violations())
        .filter_map(|violation| match violation {
            crate::Violation::Unrequired { symbol, cause, .. } => symbol
                .as_deref()
                .filter(|symbol| symbol.starts_with("uses:ColumnKind."))
                .map(|symbol| (symbol.to_owned(), cause.label().to_owned())),
            _ => None,
        })
        .collect();
    rows.sort();
    rows
}

#[test]
fn pagination_grant_never_changes_unrelated_enum_member_verdicts() {
    let denied: Vec<_> = MEMBERS
        .iter()
        .map(|member| {
            (
                format!("uses:ColumnKind.{member}"),
                "dependency member access not granted".to_owned(),
            )
        })
        .collect();
    let mut sorted = denied.clone();
    sorted.sort();
    for grant_pagination in [true, false] {
        let out = kind_access(grant_pagination, false);
        assert_eq!(
            kind_rows(&out),
            sorted,
            "pagination grant: {grant_pagination}"
        );
        assert_eq!(verdict(&out, "REQ").0, "FAIL");
        let out = kind_access(grant_pagination, true);
        assert!(
            kind_rows(&out).is_empty(),
            "pagination grant: {grant_pagination}"
        );
    }
}
