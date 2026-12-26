// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Isolate member grants across types (#2633) and compiler configurations.

use super::*;

const MEMBERS: [&str; 3] = ["TEXT", "INTEGER", "BINARY"];

#[test]
fn a_build_cannot_supply_another_builds_member() {
    let out = field_access(Proof::OtherConfiguration, false).unwrap();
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
            field_public: None,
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

#[test]
fn return_type_transport_never_grants_an_unlisted_method() {
    for unrelated in [false, true] {
        let mut root = node("sys");
        root["rules"] = json!([rule("REQ", "complete_requires", json!({}))]);
        let mut provider = node("provider");
        provider["types"] = json!([
            {"kind":"record", "name":"Order", "binding":"native.provider:Order",
             "fields":[{"name":"total","type":"integer"}]},
            {"kind":"record", "name":"Cart", "binding":"native.provider:Cart",
             "fields":[{"name":"count","type":"integer"}]}
        ]);
        provider["provides"] = json!([{"id":"api","operations":[
            {"name":"load","binding":"native.provider:load",
             "signature":{"parameters":[],"returns":"Order"}},
            {"name":"amount","binding":"native.provider.Order:amount"}
        ]}]);
        let mut consumer = node("consumer");
        consumer["requires"] = json!([{
            "component":"provider", "rationale":"Load an order.", "through":["api.load"]
        }]);
        if unrelated {
            consumer["requires"][0]["uses"] = json!([{"type":"Cart","members":["count"]}]);
        }
        let mut reply = order_reply("EVD-entry", true);
        let sites = &mut reply.facts.written_sites.as_mut().unwrap().configurations[0].sites;
        if let Use::Operation { member, .. } = &mut sites[0].used {
            *member = Some("amount".into());
        }
        let out = evaluate_reply(root, provider, consumer, reply);
        assert_eq!(
            verdict(&out, "REQ").0,
            "FAIL",
            "unrelated uses: {unrelated}"
        );
    }
}

#[test]
fn same_module_alias_cannot_lend_a_method_grant_in_either_order() {
    for reverse in [false, true] {
        let mut root = node("sys");
        root["rules"] = json!([rule("REQ", "complete_requires", json!({}))]);
        let mut provider = node("provider");
        provider["types"] = json!(["Order", "Other"].map(|name| json!({
            "kind":"opaque", "name":name, "binding":format!("native.provider:{name}"),
            "methods":[{"name":"amount"}]
        })));
        let mut consumer = node("consumer");
        consumer["requires"] = json!([{
            "component":"provider", "rationale":"Read only Order.", "through":[],
            "uses":[{"type":"Order","members":["amount"]},{"type":"Other","members":[]}]
        }]);
        let mut reply = order_reply("EVD-entry", true);
        let cfg = &mut reply.facts.written_sites.as_mut().unwrap().configurations[0];
        cfg.sites.truncate(1);
        if let Use::Operation { member, .. } = &mut cfg.sites[0].used {
            *member = Some("amount".into());
        }
        let mut alias = cfg.bindings[0].clone();
        alias.name = "Other".into();
        cfg.bindings.push(alias);
        if reverse {
            cfg.bindings.reverse();
        }
        let out = evaluate_reply(root, provider, consumer, reply);
        assert_eq!(verdict(&out, "REQ").0, "UNKNOWN", "reverse: {reverse}");
    }
}

#[test]
fn targetless_observations_do_not_discharge_partial_crossings() {
    // Before the amendment of AD-4112, the granted `total` also gave UNKNOWN.
    let cases = [
        ("app.provider.Order.total", "PASS"),
        ("app.provider.Order.secret", "UNKNOWN"),
    ];
    for (target, expected, reverse) in cases
        .iter()
        .flat_map(|(target, expected)| [false, true].map(|r| (*target, *expected, r)))
    {
        let grants =
            json!([{"component":"provider","rationale":"Order totals.","through":["order"]}]);
        let out = eval_profile_requires(Profile::Python, grants, true, |reply| {
            push_python_provider_symbols(reply);
            let mut rows = [
                ("REF-open", None, Status::Unresolved),
                ("REF-part", Some(target), Status::PartiallyResolved),
            ];
            if reverse {
                rows.reverse();
            }
            for (id, target, status) in rows {
                push_ref_edge(reply, id, target, status);
            }
        });
        assert_eq!(verdict(&out, "REQ").0, expected, "{target}");
    }
}

/// #3055, the shape of the `native-contract` grant: `through: []` and two `types`. The two types are
/// usable. A third type of the provider and a member that no `uses` lists are each a FAIL.
#[test]
fn a_types_only_grant_permits_its_types_and_nothing_else_of_the_provider() {
    let decide = |name: &str, member: Option<&str>| {
        let mut root = node("sys");
        root["rules"] = json!([rule("REQ", "complete_requires", json!({}))]);
        let mut provider = node("provider");
        provider["types"] = json!(["Ecosystem", "Language", "Other"].map(|name| json!({
            "kind": "opaque", "name": name, "binding": format!("native.provider:{name}"),
            "methods": [{"name": "family"}]
        })));
        let mut consumer = node("consumer");
        consumer["requires"] = json!([{
            "component": "provider", "rationale": "Name the ecosystem of a library.",
            "through": [], "types": ["Ecosystem", "Language"]
        }]);
        let mut reply = order_reply("EVD-entry", true);
        let cfg = &mut reply.facts.written_sites.as_mut().unwrap().configurations[0];
        cfg.bindings = ["Ecosystem", "Language", "Other"]
            .map(|name| Binding {
                original_identity: None,
                reexport_definition: None,
                module: "native.provider".into(),
                name: name.into(),
                identity: format!("ID-{name}"),
                exposed: true,
            })
            .to_vec();
        // The written name binds to the provider type, as `use provider::Ecosystem` does.
        cfg.sites = vec![Site {
            source: "native.consumer".into(),
            evidence: "EVD-entry".into(),
            identity: Some("ENTRY".into()),
            target_kind: None,
            other_crate: false,
            used: Use::Entry {
                module: "native.provider".into(),
                name: Some(name.into()),
                identity: format!("ID-{name}"),
                prefix: false,
                origin: None,
            },
        }];
        if let Some(member) = member {
            cfg.sites.push(Site {
                source: "native.consumer".into(),
                target_kind: None,
                other_crate: false,
                evidence: "EVD-field".into(),
                identity: None,
                used: Use::Operation {
                    module: Some("native.provider".into()),
                    facade: None,
                    name: name.into(),
                    owner: Some(format!("ID-{name}")),
                    member: Some(member.into()),
                    field: false,
                    field_public: None,
                    callable: format!("HASH-{member}"),
                    nominal: true,
                    implementation: None,
                },
            });
        }
        verdict(&evaluate_reply(root, provider, consumer, reply), "REQ")
    };
    for (name, member, expected) in [
        ("Ecosystem", None, "PASS"),
        ("Language", None, "PASS"),
        ("Other", None, "FAIL"),
        ("Ecosystem", Some("family"), "FAIL"),
    ] {
        let (word, reason) = decide(name, member);
        assert_eq!(word, expected, "{name} {member:?}: {reason:?}");
    }
}
