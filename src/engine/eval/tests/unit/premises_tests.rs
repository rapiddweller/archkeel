// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn only_an_exact_review_of_a_relied_on_external_user_can_qualify_a_pass() {
    use crate::evidence_scope_controls_tests::unused_public_model;
    use crate::evidence_scope_tests::RustOpts;
    use crate::Conformity;
    use serde_json::json;

    let digest = "2b0e4806d601da7a2fe937013a8c6a20a0d1a0c98199813a5222f187a8a8a7ab";
    let revision = "a".repeat(40);
    let grants = BTreeMap::from([(digest.to_owned(), BTreeSet::from(["reviewer".to_owned()]))]);
    let reviews = WindowReviews::new(revision.clone(), BTreeMap::new(), grants.clone());
    let windows = WindowReviews::new(revision.clone(), grants.clone(), BTreeMap::new());
    let stale = WindowReviews::new("b".repeat(40), BTreeMap::new(), grants);
    let check = |used, gap, review: &WindowReviews, consumer, rationale| {
        let model = unused_public_model(
            used,
            gap,
            &RustOpts::default(),
            json!({
                "source": "pyapp",
                "external_users": [{"symbol":"pyapp.a:Widget", "consumer":consumer, "rationale":rationale}]
            }),
        );
        let rows = crate::evaluate_verification(crate::VerificationRequest {
            model: Ok(&model),
            tree_hold: None,
            test_scope: None,
            uml: None,
            fixed: None,
            window_reviews: Some(review),
        });
        let result = rows
            .rules()
            .iter()
            .find(|r| r.rule() == "PY-UNUSED")
            .unwrap()
            .result();
        (result.conformity(), result.premises().to_vec())
    };
    let (status, evidence) = check(false, false, &reviews, "Studio", "API ü");
    assert_eq!(status, Conformity::ConditionalPass);
    assert!(
        matches!(evidence.as_slice(), [RulePremise::ExternalUser {symbol, digest: id, revision: head, approved_by}]
        if symbol == "pyapp.a:Widget" && id == digest && head == &revision && approved_by == "reviewer")
    );
    for (used, gap, review, consumer, rationale, expected) in [
        (true, false, &reviews, "Studio", "API ü", Conformity::Pass),
        (
            false,
            true,
            &reviews,
            "Studio",
            "API ü",
            Conformity::Unknown,
        ),
        (
            false,
            false,
            &windows,
            "Studio",
            "API ü",
            Conformity::Unknown,
        ),
        (false, false, &stale, "Studio", "API ü", Conformity::Unknown),
        (
            false,
            false,
            &reviews,
            "Other",
            "API ü",
            Conformity::Unknown,
        ),
        (false, false, &reviews, "Studio", "API", Conformity::Unknown),
    ] {
        let (status, evidence) = check(used, gap, review, consumer, rationale);
        assert_eq!(status, expected);
        assert!(evidence.is_empty());
    }
}
