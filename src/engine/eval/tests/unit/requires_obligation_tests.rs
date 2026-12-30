// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn grant_obligation_pass_fail_and_incomplete_coverage_unknown() {
    let reqs = json!([{
        "component": "provider",
        "rationale": "Must call ping.",
        "through": ["api.ping"],
        "obligation": "required"
    }]);

    // PASS: observed crossing exists.
    let pass = eval_python_requires(reqs.clone(), |reply| {
        add_import(
            reply,
            "IMP-1",
            "EVD-IMP-1",
            "app/consumer/__init__.py",
            "app.consumer",
            "app.provider",
            "app",
            Target::Local {
                import_id: FactId::new("IMP-1"),
                module: ModuleName::new("app.provider"),
                file: "app/provider/__init__.py".to_owned(),
                runtime_file: None,
                declaration_file: None,
            },
        );
        let imports = reply
            .facts
            .sections
            .iter_mut()
            .find_map(|s| match s {
                Section::Imports(list) => Some(list),
                _ => None,
            })
            .expect("imports section");
        if let Some(archkeel_facts::sections::ImportFact::Import(d)) =
            imports.last_mut().map(|r| &mut r.data)
        {
            d.symbol = Some("ping".to_owned());
            d.symbols_known = true;
            d.reexport_chain = Some(vec!["app.provider.ping".to_owned()]);
        }
    });
    assert_eq!(verdict(&pass, "REQ"), ("PASS".to_owned(), None));

    // FAIL: zero observed usage and consumer coverage is complete.
    let fail = eval_python_requires(reqs.clone(), |_| {});
    assert_eq!(verdict(&fail, "REQ").0, "FAIL");
    let req = fail.iter().find(|r| r.rule() == "REQ").unwrap();
    assert!(matches!(
        req.violations(),
        [crate::Violation::Unrequired {
            cause: crate::RequiresCause::UnusedRequiredGrant,
            cited,
            symbol: None,
            ..
        }] if cited.possible() && cited.evidence().is_empty()
            && cited.source_module() == "consumer" && cited.target_module() == "provider"
    ));

    // UNKNOWN: zero observed usage and consumer has a coverage gap.
    let unknown = eval_python_requires(reqs, |reply| {
        add_whole_scope_gap(reply, "EVD-gap", "app/consumer/__init__.py", "app.consumer");
    });
    assert_eq!(verdict(&unknown, "REQ").0, "UNKNOWN");
    let missing = unknown.iter().find(|r| r.rule() == "REQ").unwrap();
    assert!(missing
        .result()
        .holds()
        .iter()
        .any(|reason| reason.to_string().contains("consumer -> provider")));
}

fn eval_required_candidates(
    grant: Value,
    targets: &[&str],
    status: Status,
    count: Option<i64>,
    truncated: Option<bool>,
    open_member: Option<&str>,
) -> Vec<crate::Outcome> {
    let configure = |provider: &mut Value| {
        provider["types"] = json!([
            {
                "kind": "record",
                "name": "Order",
                "binding": "app.provider:Order",
                "fields": [{"name": "total", "type": "integer"}, {"name": "secret", "type": "text"}]
            },
            {
                "kind": "record",
                "name": "Token",
                "binding": "app.provider:Token",
                "fields": [{"name": "raw", "type": "text"}]
            }
        ]);
    };
    evaluate_provider(Profile::Python, json!([grant]), true, configure, |reply| {
        push_python_provider_symbols(reply);
        list_members(reply, true);
        push_ref_edge(reply, "REF-union", None, status);
        set_classes(reply, targets, open_member);
        if let Some(ReferenceFact::Reference(read)) = reply
            .facts
            .sections
            .iter_mut()
            .find_map(|s| match s {
                Section::References(rows) => rows.last_mut(),
                _ => None,
            })
            .map(|r| &mut r.data)
        {
            read.candidate_count = count;
            read.candidates_truncated = truncated;
        }
    })
}

fn is_unused_required(out: &[crate::Outcome]) -> bool {
    out.iter().flat_map(|o| o.violations()).any(|v| {
        matches!(
            v,
            crate::Violation::Unrequired {
                cause: crate::RequiresCause::UnusedRequiredGrant,
                ..
            }
        )
    })
}

fn required_both_grant() -> Value {
    json!({
        "component": "provider",
        "rationale": "Use Order or Token from provider.",
        "through": ["api"],
        "uses": [
            {"type": "Order", "members": ["total"]},
            {"type": "Token", "members": ["raw"]}
        ],
        "obligation": "required"
    })
}

#[test]
fn required_grant_counts_complete_same_provider_candidates() {
    let base = required_both_grant();
    let both = ["app.provider.Order.total", "app.provider.Token.raw"];

    // Complete list where all candidates belong to provider counts as used (PASS).
    let pass = eval_required_candidates(base, &both, Status::Resolved, Some(2), Some(false), None);
    assert_eq!(
        verdict(&pass, "REQ").0,
        "PASS",
        "{:?}",
        verdict(&pass, "REQ").1
    );
    assert!(!is_unused_required(&pass));

    // Restricted `uses` covering only one class is NOT unused, yet stays UNKNOWN (never PASS).
    let restricted = json!({
        "component": "provider",
        "rationale": "Read Order.total only.",
        "through": [],
        "uses": [{"type": "Order", "members": ["total"]}],
        "obligation": "required"
    });
    let held = eval_required_candidates(
        restricted,
        &both,
        Status::Resolved,
        Some(2),
        Some(false),
        None,
    );
    assert_eq!(
        verdict(&held, "REQ").0,
        "UNKNOWN",
        "{:?}",
        verdict(&held, "REQ").1
    );
    assert!(!is_unused_required(&held));
}

#[test]
fn required_grant_rejects_incomplete_or_mixed_candidates() {
    let base = required_both_grant();
    let both = ["app.provider.Order.total", "app.provider.Token.raw"];

    // Truncated, unknown truncation, or incomplete count must still fail as unused.
    for (label, count, truncated) in [
        ("truncated", Some(2), Some(true)),
        ("truncation_unknown", Some(2), None),
        ("count_mismatch", Some(3), Some(false)),
    ] {
        let out = eval_required_candidates(
            base.clone(),
            &both,
            Status::Resolved,
            count,
            truncated,
            None,
        );
        assert_eq!(verdict(&out, "REQ").0, "FAIL", "{label}");
        assert!(is_unused_required(&out), "{label}");
    }

    // Mixed providers and unresolved sites without candidates must still fail as unused.
    for (label, targets, status, open) in [
        (
            "mixed_stdlib",
            vec!["app.provider.Order.total", "pathlib.PurePath.name"],
            Status::Resolved,
            None,
        ),
        (
            "mixed_consumer",
            vec!["app.provider.Order.total", "app.consumer.run"],
            Status::Resolved,
            None,
        ),
        ("unresolved_empty", vec![], Status::Unresolved, Some("code")),
        (
            "duplicate_targets",
            vec!["app.provider.Order.total", "app.provider.Order.total"],
            Status::Resolved,
            None,
        ),
    ] {
        let count = i64::try_from(targets.len()).ok();
        let out =
            eval_required_candidates(base.clone(), &targets, status, count, Some(false), open);
        assert_eq!(verdict(&out, "REQ").0, "FAIL", "{label}");
        assert!(is_unused_required(&out), "{label}");
    }

    // Zero uses still fails as unused.
    let zero_grant = json!({
        "component": "provider",
        "rationale": "Must use provider.",
        "through": ["api"],
        "obligation": "required"
    });
    let empty = eval_profile_requires(Profile::Python, json!([zero_grant]), true, |reply| {
        push_python_provider_symbols(reply);
        list_members(reply, true);
    });
    assert_eq!(verdict(&empty, "REQ").0, "FAIL");
    assert!(is_unused_required(&empty));
}
