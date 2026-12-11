// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use serde_json::json;

use super::*;

fn no_ancestry(_: &str, _: &str) -> bool {
    false
}

#[test]
fn only_a_canonical_github_origin_names_the_repository() {
    assert_eq!(
        github_repo("https://github.com/org/product.git"),
        Some(("org", "product"))
    );
    assert_eq!(
        github_repo("git@github.com:org/product"),
        Some(("org", "product"))
    );
    for other in [
        "https://github.com.example.com/org/product",
        "https://github.com/org/product/other",
        "https://github.com/org/../other",
        "https://github.com/org/product#99",
    ] {
        assert_eq!(github_repo(other), None, "{other}");
    }
}

#[test]
fn owner_can_authorize_their_own_exact_head_without_protection() {
    let head = "a".repeat(40);
    let entry = "b".repeat(64);
    let review = json!({
        "state":"COMMENTED", "lastEditedAt":null, "body":format!("ArchKeel-Window: {entry}"),
        "commit":{"oid":head}, "author":{"__typename":"User","login":"owner"}
    });
    let mut pr = json!({
        "headRefOid":head, "baseRefName":"main", "merged":false, "reviewDecision":null,
        "author":{"login":"owner"},
        "reviews":{"pageInfo":{"hasPreviousPage":false},"nodes":[review]}
    });
    let read =
        |value: &serde_json::Value| serde_json::from_value::<PullRequest>(value.clone()).unwrap();
    let owner = Actor {
        login: "owner".into(),
        kind: Some(ActorKind::User),
    };
    let authorized = |actor: &str| is_owner(&owner, actor, || None);
    let expected = WindowReviews::from([(entry, ["owner".into()].into())]);
    assert_eq!(
        grants(
            &read(&pr),
            &head,
            Governance::Owner,
            authorized,
            no_ancestry
        ),
        expected
    );
    assert!(grants(
        &read(&pr),
        &head,
        Governance::Independent,
        authorized,
        no_ancestry
    )
    .is_empty());
    for (path, changed) in [
        ("/headRefOid", json!("c".repeat(40))),
        ("/reviews/nodes/0/commit/oid", json!("c".repeat(40))),
        ("/reviews/nodes/0/author/login", json!("maintainer")),
        ("/reviews/nodes/0/author/__typename", json!("Bot")),
        ("/reviews/nodes/0/state", json!("PENDING")),
        ("/reviews/nodes/0/state", json!("APPROVED")),
        (
            "/reviews/nodes/0/lastEditedAt",
            json!("2026-12-11T00:00:00Z"),
        ),
        ("/reviews/nodes/0/body", json!("Agent proposal")),
    ] {
        let mut altered = pr.clone();
        *altered.pointer_mut(path).unwrap() = changed;
        assert!(
            grants(
                &read(&altered),
                &head,
                Governance::Owner,
                authorized,
                no_ancestry
            )
            .is_empty(),
            "{path}"
        );
    }
    let mut withdrawn = review;
    withdrawn["body"] = json!("Withdraw the window decisions.");
    pr["reviews"]["nodes"]
        .as_array_mut()
        .unwrap()
        .push(withdrawn);
    assert!(grants(
        &read(&pr),
        &head,
        Governance::Owner,
        authorized,
        no_ancestry
    )
    .is_empty());
}

#[test]
fn only_active_organization_owners_can_authorize() {
    let org = Actor {
        login: "org".into(),
        kind: Some(ActorKind::Organization),
    };
    for (role, state, expected) in [
        ("admin", "active", true),
        ("member", "active", false),
        ("admin", "pending", false),
    ] {
        assert_eq!(
            is_owner(&org, "user", || {
                serde_json::from_value(json!({"role":role,"state":state})).ok()
            }),
            expected
        );
    }
    assert!(!is_owner(&org, "user", || None));
}

#[test]
fn protected_reviews_bind_only_the_current_exact_entry() {
    let head = "a".repeat(40);
    let entry = "b".repeat(64);
    let review = json!({
        "state":"APPROVED", "body":format!("Reviewed.\nArchKeel-Window: {entry}"),
        "commit":{"oid":head}, "author":{"__typename":"User","login":"reviewer"}
    });
    let mut pr = json!({
        "headRefOid":head, "baseRefName":"main", "merged":false, "reviewDecision":"APPROVED",
        "author":{"login":"writer"},
        "reviews":{"pageInfo":{"hasPreviousPage":false},"nodes":[review]}
    });
    let read =
        |value: &serde_json::Value| serde_json::from_value::<PullRequest>(value.clone()).unwrap();
    let authorize = |actor: &str| actor == "reviewer";
    assert_eq!(
        grants(
            &read(&pr),
            &head,
            Governance::Independent,
            authorize,
            no_ancestry
        ),
        WindowReviews::from([(entry, ["reviewer".to_owned()].into())])
    );
    assert!(grants(
        &read(&pr),
        &"c".repeat(40),
        Governance::Independent,
        authorize,
        no_ancestry
    )
    .is_empty());
    assert!(grants(
        &read(&pr),
        &head,
        Governance::Independent,
        |_| false,
        no_ancestry
    )
    .is_empty());
    for (path, changed) in [
        ("/author/login", json!("reviewer")),
        ("/reviews/nodes/0/author/__typename", json!("Bot")),
        ("/reviews/nodes/0/commit/oid", json!("c".repeat(40))),
        ("/reviews/nodes/0/body", json!("Reviewed.")),
        ("/reviews/nodes/0/state", json!("DISMISSED")),
        ("/reviews/pageInfo/hasPreviousPage", json!(true)),
        ("/reviewDecision", json!("REVIEW_REQUIRED")),
    ] {
        let mut altered = pr.clone();
        *altered.pointer_mut(path).unwrap() = changed;
        assert!(
            grants(
                &read(&altered),
                &head,
                Governance::Independent,
                authorize,
                no_ancestry
            )
            .is_empty(),
            "{path}"
        );
    }
    let mut second = review.clone();
    second["author"]["login"] = json!("reviewer-two");
    let mut combined = pr.clone();
    combined["reviews"]["nodes"]
        .as_array_mut()
        .unwrap()
        .push(second);
    let simultaneous = grants(
        &read(&combined),
        &head,
        Governance::Independent,
        |_| true,
        no_ancestry,
    );
    assert!(simultaneous.values().any(|reviewers| reviewers.len() == 2));
    let mut revoked = review;
    revoked["state"] = json!("CHANGES_REQUESTED");
    pr["reviews"]["nodes"].as_array_mut().unwrap().push(revoked);
    assert!(grants(
        &read(&pr),
        &head,
        Governance::Independent,
        authorize,
        no_ancestry
    )
    .is_empty());
}

#[test]
fn owner_decision_follows_the_attested_merge_parent() {
    let reviewed = "a".repeat(40);
    let base = "b".repeat(40);
    let integrated = "c".repeat(40);
    let descendant = "d".repeat(40);
    let moved_head = "e".repeat(40);
    let entry = "f".repeat(64);
    let mut raw = json!({
        "headRefOid":moved_head, "baseRefName":"main", "merged":true,
        "mergeCommit":{"oid":integrated,"parents":{"totalCount":2,"nodes":[{"oid":base},{"oid":reviewed}]}},
        "reviewDecision":null, "author":{"login":"owner"},
        "reviews":{"pageInfo":{"hasPreviousPage":false},"nodes":[{
            "state":"COMMENTED", "body":format!("ArchKeel-Window: {entry}"),
            "commit":{"oid":reviewed}, "author":{"__typename":"User","login":"owner"}
        }]}
    });
    let read =
        |value: &serde_json::Value| serde_json::from_value::<PullRequest>(value.clone()).unwrap();
    let pr = read(&raw);
    let authorize = |actor: &str| actor == "owner";
    let expected = WindowReviews::from([(entry, ["owner".into()].into())]);
    for source in [&reviewed, &integrated] {
        assert_eq!(
            grants(&pr, source, Governance::Owner, authorize, no_ancestry),
            expected
        );
    }

    let proved = |merge: &str, scanned: &str| merge == integrated && scanned == descendant;
    assert_eq!(
        grants(&pr, &descendant, Governance::Owner, authorize, proved),
        expected
    );
    for source in [&descendant, &base, &moved_head] {
        assert!(grants(&pr, source, Governance::Owner, authorize, no_ancestry).is_empty());
    }
    assert!(grants(&pr, &descendant, Governance::Owner, |_| false, proved).is_empty());

    for (field, invalid) in [
        ("/merged", json!(false)),
        ("/mergeCommit", json!(null)),
        ("/mergeCommit/oid", json!("main")),
        ("/mergeCommit/parents/nodes", json!([{"oid":base}])),
        (
            "/mergeCommit/parents/nodes",
            json!([{"oid":base},{"oid":reviewed},{"oid":moved_head}]),
        ),
        ("/mergeCommit/parents/nodes/1/oid", json!(moved_head)),
        ("/reviews/nodes/0/commit/oid", json!(moved_head)),
    ] {
        let mut invalid_pr = raw.clone();
        *invalid_pr.pointer_mut(field).unwrap() = invalid;
        assert!(
            grants(
                &read(&invalid_pr),
                &integrated,
                Governance::Owner,
                authorize,
                no_ancestry
            )
            .is_empty(),
            "{field}"
        );
    }

    // Independent governance still has no integrated-head path.
    raw["headRefOid"] = json!(reviewed);
    raw["reviewDecision"] = json!("APPROVED");
    raw["author"]["login"] = json!("writer");
    raw["reviews"]["nodes"][0]["state"] = json!("APPROVED");
    let pr = read(&raw);
    assert_eq!(
        grants(
            &pr,
            &reviewed,
            Governance::Independent,
            authorize,
            no_ancestry
        ),
        expected
    );
    assert!(grants(&pr, &descendant, Governance::Independent, authorize, proved).is_empty());
}

#[test]
fn comparison_must_identify_the_integrated_commit_as_the_ancestor() {
    let integrated = "a".repeat(40);
    for (status, base, merge_base, expected) in [
        ("ahead", integrated.as_str(), integrated.as_str(), true),
        ("diverged", integrated.as_str(), integrated.as_str(), false),
        ("ahead", "other", integrated.as_str(), false),
        ("ahead", integrated.as_str(), "other", false),
    ] {
        let comparison: CommitComparison = serde_json::from_value(json!({
            "status":status, "base_commit":{"sha":base}, "merge_base_commit":{"sha":merge_base}
        }))
        .unwrap();
        assert_eq!(comparison.proves_descendant(&integrated), expected);
    }
}

#[test]
fn owner_can_verify_exact_head_after_one_parent_merge() {
    let reviewed = "a".repeat(40);
    let base = "b".repeat(40);
    let integrated = "c".repeat(40);
    let descendant = "d".repeat(40);
    let moved_head = "e".repeat(40);
    let entry = "f".repeat(64);
    let mut raw = json!({
        "headRefOid":reviewed, "baseRefName":"main", "merged":true,
        "mergeCommit":{"oid":integrated,"parents":{"totalCount":1,"nodes":[{"oid":base}]}},
        "reviewDecision":null, "author":{"login":"owner"},
        "reviews":{"pageInfo":{"hasPreviousPage":false},"nodes":[{
            "state":"COMMENTED", "body":format!("ArchKeel-Window: {entry}"),
            "commit":{"oid":reviewed}, "author":{"__typename":"User","login":"owner"}
        }]}
    });
    let check = |value: &serde_json::Value, scanned: &str| {
        let pr: PullRequest = serde_json::from_value(value.clone()).unwrap();
        grants(
            &pr,
            scanned,
            Governance::Owner,
            |actor| actor == "owner",
            |_, _| panic!("one-parent merge must not use ancestry"),
        )
    };
    assert_eq!(
        check(&raw, &reviewed),
        WindowReviews::from([(entry, ["owner".into()].into())])
    );
    for source in [&integrated, &descendant, &base] {
        assert!(check(&raw, source).is_empty());
    }
    for (field, invalid) in [
        ("/mergeCommit", json!(null)),
        ("/mergeCommit/oid", json!("main")),
        ("/mergeCommit/parents/totalCount", json!(2)),
        ("/mergeCommit/parents/nodes/0/oid", json!("main")),
    ] {
        let mut invalid_pr = raw.clone();
        *invalid_pr.pointer_mut(field).unwrap() = invalid;
        assert!(check(&invalid_pr, &reviewed).is_empty(), "{field}");
    }
    raw["headRefOid"] = json!(moved_head);
    assert!(check(&raw, &moved_head).is_empty());
    raw["headRefOid"] = json!(integrated);
    raw["reviews"]["nodes"][0]["commit"]["oid"] = json!(integrated);
    assert!(check(&raw, &integrated).is_empty());
}
