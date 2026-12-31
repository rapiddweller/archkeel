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

fn item_route(gap: archkeel_model::InterfaceGap, cause: Option<RouteWithheld>) -> HeldImport {
    HeldImport {
        gap,
        source: "app.a".to_owned(),
        target: "app.b".to_owned(),
        name: Some("item".to_owned()),
        cause: cause.map(|kind| (kind, Some("app.mid".to_owned()))),
        written_cause: None,
        site_id: None,
        evidence: vec!["EVD-ROUTE".to_owned()],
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
    let rows = collect_blockers(&[], &[], &causes, &BTreeMap::new(), |_| Vec::new());
    assert_eq!(rows.len(), 1);
    let json = serde_json::to_value(&rows[0]).unwrap();
    assert_eq!(json["kind"], "written_site");
    assert_eq!(json["rules"], serde_json::json!(["R1", "R2"]));
    assert_eq!(json["evidence"], serde_json::json!(["EVD-1"]));
}

#[test]
fn item_route_distinct_gap_or_cause_never_collides() {
    use archkeel_model::InterfaceGap;

    let holds = BTreeMap::from([(
        "R".to_owned(),
        vec![
            Reason::from(Cause::ItemRoute(Box::new(item_route(
                InterfaceGap::PublicationRoute,
                Some(RouteWithheld::AmbiguousReexport),
            )))),
            Reason::from(Cause::ItemRoute(Box::new(item_route(
                InterfaceGap::ConstantPublicationRoute,
                Some(RouteWithheld::AmbiguousReexport),
            )))),
            Reason::from(Cause::ItemRoute(Box::new(item_route(
                InterfaceGap::PublicationRoute,
                Some(RouteWithheld::UncertainHop),
            )))),
        ],
    )]);
    let rows = collect_blockers(&[], &[], &BTreeMap::new(), &holds, |_| Vec::new());
    assert_eq!(rows.len(), 3);
    let values: Vec<_> = rows
        .iter()
        .map(|row| serde_json::to_value(row).unwrap())
        .collect();
    let pairs: BTreeSet<_> = values
        .iter()
        .map(|v| (v["gap"].as_str().unwrap(), v["cause"].as_str().unwrap()))
        .collect();
    assert_eq!(
        pairs,
        BTreeSet::from([
            (
                "interface_boundary: unproven publication route",
                "ambiguous_reexport"
            ),
            (
                "interface_boundary: unproven constant publication route",
                "ambiguous_reexport"
            ),
            (
                "interface_boundary: unproven publication route",
                "uncertain_hop"
            ),
        ])
    );
}

#[test]
fn secondary_and_fail_rule_holds_preserve_all_blockers() {
    let written_one = Reason::from(Cause::WrittenSites(vec![written_site(
        Some(UnresolvedCause::ClosureCall),
        Some("S1"),
    )]));
    let written_two = Reason::from(Cause::WrittenSites(vec![written_site(
        Some(UnresolvedCause::MissingCompilerBinding),
        Some("S2"),
    )]));
    let route = Reason::from(Cause::ItemRoute(Box::new(item_route(
        archkeel_model::InterfaceGap::UnreadBinding,
        Some(RouteWithheld::UncertainHop),
    ))));
    let imports = vec![UnresolvedImport {
        id: "IMP-1".to_owned(),
        source: "app.a".to_owned(),
        target: "missing".to_owned(),
        evidence: vec!["EVD-IMP".to_owned()],
    }];
    let unknown_imports = Reason::Incomplete(Incomplete::UnknownImports(1));
    let causes = BTreeMap::from([("UNKNOWN-RULE".to_owned(), written_one.clone())]);
    let rule_holds = BTreeMap::from([
        (
            "UNKNOWN-RULE".to_owned(),
            vec![
                written_one,
                written_two.clone(),
                route.clone(),
                unknown_imports.clone(),
            ],
        ),
        (
            "FAIL-RULE".to_owned(),
            vec![written_two, route, unknown_imports],
        ),
    ]);
    let rows = collect_blockers(&[], &imports, &causes, &rule_holds, |_| Vec::new());
    let values: Vec<_> = rows
        .iter()
        .map(|row| serde_json::to_value(row).unwrap())
        .collect();
    assert_eq!(values.len(), 4);
    assert!(values.iter().any(|v| v["kind"] == "written_site"
        && v["id"] == "S1"
        && v["rules"] == serde_json::json!(["UNKNOWN-RULE"])));
    assert!(values.iter().any(|v| v["kind"] == "written_site"
        && v["id"] == "S2"
        && v["rules"] == serde_json::json!(["FAIL-RULE", "UNKNOWN-RULE"])));
    assert!(values.iter().any(|v| v["kind"] == "item_route"
        && v["rules"] == serde_json::json!(["FAIL-RULE", "UNKNOWN-RULE"])));
    assert!(values.iter().any(|v| v["kind"] == "unresolved_import"
        && v["id"] == "IMP-1"
        && v["rules"] == serde_json::json!(["FAIL-RULE", "UNKNOWN-RULE"])));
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
