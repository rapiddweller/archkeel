// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use serde_json::json;

use super::*;

impl Grants {
    pub(super) fn is_empty(&self) -> bool {
        self.windows.is_empty() && self.external_users.is_empty()
    }
}

pub(super) fn grants(
    pr: &PullRequest,
    scanned: &str,
    governance: Governance,
    authorized: &[&str],
    comparison: Option<&serde_json::Value>,
) -> Grants {
    let owner = Actor {
        login: authorized
            .first()
            .copied()
            .unwrap_or("other")
            .to_uppercase(),
        kind: Some(ActorKind::User),
    };
    let mut replies = BTreeMap::new();
    if governance == Governance::Independent {
        replies.insert(
            "repos/org/app/rules/branches/%6D%61%69%6E".into(),
            json!([{"type":"pull_request","parameters":{"required_approving_review_count":1}}]),
        );
        for reviewer in authorized {
            replies.insert(
                format!("repos/org/app/collaborators/{reviewer}/permission"),
                json!({"permission":"write"}),
            );
        }
    }
    if let Some(value) = comparison {
        let base = value["base_commit"]["sha"].as_str().unwrap();
        replies.insert(
            format!("repos/org/app/compare/{base}...{scanned}?per_page=1"),
            value.clone(),
        );
    }
    fetch_grants(
        pr,
        scanned,
        governance,
        &owner,
        "org",
        "org/app",
        &ReviewApi::Fixture(replies),
    )
    .unwrap()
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
        "state":"COMMENTED", "lastEditedAt":null, "body":format!("ArchKeel-Window: {entry}\nArchKeel-External-User: {entry}"),
        "submittedAt":"2026-12-11T05:30:59Z", "commit":{"oid":head}, "author":{"__typename":"User","login":"owner"}
    });
    let mut pr = json!({
        "headRefOid":head, "baseRefName":"main", "merged":false, "reviewDecision":null,
        "author":{"login":"owner"},
        "reviews":{"pageInfo":{"hasPreviousPage":false},"nodes":[review]}
    });
    let read =
        |value: &serde_json::Value| serde_json::from_value::<PullRequest>(value.clone()).unwrap();
    let authorized = &["owner"];
    let expected = Grants {
        windows: BTreeMap::from([(entry, ["owner".into()].into())]),
        ..Grants::default()
    };
    assert_eq!(
        grants(&read(&pr), &head, Governance::Owner, authorized, None),
        expected
    );
    assert!(grants(&read(&pr), &head, Governance::Independent, authorized, None).is_empty());
    check_owner_membership(&read(&pr), &head);
    // An open PR's synthetic merge has no attested integration.
    let mut synthetic = pr.clone();
    synthetic["mergeCommit"] = json!({
        "oid":"c".repeat(40),
        "parents":{"totalCount":2,"nodes":[{"oid":"d".repeat(40)},{"oid":head}]}
    });
    let synthetic_oid = "c".repeat(40);
    let comparison = json!({
        "status":"ahead",
        "base_commit":{"sha":synthetic_oid},
        "merge_base_commit":{"sha":synthetic_oid}
    });
    let synthetic = read(&synthetic);
    assert!(review_scope_choice(&synthetic, &synthetic_oid, Governance::Owner).is_none());
    assert!(grants(
        &synthetic,
        &synthetic_oid,
        Governance::Owner,
        authorized,
        Some(&comparison)
    )
    .is_empty());
    for (path, changed) in [
        ("/reviews/nodes", json!([])),
        ("/reviews/nodes/0/submittedAt", json!(null)),
        ("/reviews/nodes/0/submittedAt", json!("invalid")),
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
            grants(&read(&altered), &head, Governance::Owner, authorized, None).is_empty(),
            "{path}"
        );
    }
    let mut withdrawn = review;
    withdrawn["body"] = json!("Withdraw the window decisions.");
    pr["reviews"]["nodes"]
        .as_array_mut()
        .unwrap()
        .push(withdrawn);
    assert!(grants(&read(&pr), &head, Governance::Owner, authorized, None).is_empty());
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
            is_owner(
                &org,
                "user",
                serde_json::from_value(json!({"role":role,"state":state}))
                    .ok()
                    .as_ref(),
            ),
            expected
        );
    }
    assert!(!is_owner(&org, "user", None));
    let user = Actor {
        login: "Alice".into(),
        kind: Some(ActorKind::User),
    };
    assert!(is_owner(&user, "alice", None));
    assert!(!is_owner(&user, "other", None));
}

fn reject_missing_protection_and_read_only_access(pr: &PullRequest, head: &str) {
    let owner = Actor {
        login: "org".into(),
        kind: Some(ActorKind::Organization),
    };
    let access = |replies| {
        fetch_grants(
            pr,
            head,
            Governance::Independent,
            &owner,
            "org",
            "org/app",
            &ReviewApi::Fixture(replies),
        )
    };
    assert!(access(BTreeMap::new()).is_none());
    let read_only = BTreeMap::from([
        (
            "repos/org/app/rules/branches/%6D%61%69%6E".into(),
            json!([{"type":"pull_request","parameters":{"required_approving_review_count":1}}]),
        ),
        (
            "repos/org/app/collaborators/reviewer/permission".into(),
            json!({"permission":"read"}),
        ),
    ]);
    assert!(access(read_only).unwrap().is_empty());
}

#[test]
fn protected_reviews_bind_only_the_current_exact_entry() {
    let head = "a".repeat(40);
    let entry = "b".repeat(64);
    let review = json!({
        "state":"APPROVED", "lastEditedAt":null, "body":format!("Reviewed.\nArchKeel-Window: {entry}\nArchKeel-External-User: {entry}"),
        "submittedAt":"2026-12-11T05:30:59Z", "commit":{"oid":head}, "author":{"__typename":"User","login":"reviewer"}
    });
    let mut pr = json!({
        "headRefOid":head, "baseRefName":"main", "merged":false, "reviewDecision":"APPROVED",
        "author":{"login":"writer"},
        "reviews":{"pageInfo":{"hasPreviousPage":false},"nodes":[review]}
    });
    let read =
        |value: &serde_json::Value| serde_json::from_value::<PullRequest>(value.clone()).unwrap();
    reject_missing_protection_and_read_only_access(&read(&pr), &head);
    let authorize = &["reviewer"];
    assert_eq!(
        grants(&read(&pr), &head, Governance::Independent, authorize, None),
        Grants {
            windows: BTreeMap::from([(entry.clone(), ["reviewer".to_owned()].into())]),
            external_users: BTreeMap::from([(entry, ["reviewer".to_owned()].into())])
        }
    );
    assert!(grants(
        &read(&pr),
        &"c".repeat(40),
        Governance::Independent,
        authorize,
        None
    )
    .is_empty());
    assert!(grants(&read(&pr), &head, Governance::Independent, &[], None).is_empty());
    for (path, changed) in [
        ("/reviews/nodes/0/submittedAt", json!(null)),
        (
            "/reviews/nodes/0/lastEditedAt",
            json!("2026-12-11T05:32:00Z"),
        ),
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
                None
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
        &["reviewer", "reviewer-two"],
        None,
    );
    assert!(simultaneous
        .windows
        .values()
        .any(|reviewers| reviewers.len() == 2));
    let mut revoked = review;
    revoked["state"] = json!("CHANGES_REQUESTED");
    pr["reviews"]["nodes"].as_array_mut().unwrap().push(revoked);
    assert!(grants(&read(&pr), &head, Governance::Independent, authorize, None).is_empty());
}

#[test]
fn the_review_response_must_explicitly_report_edit_status() {
    let incomplete = json!({
        "state":"APPROVED", "body":"Reviewed.", "submittedAt":"2026-12-11T05:30:59Z",
        "commit":{"oid":"a".repeat(40)}, "author":{"__typename":"User","login":"reviewer"}
    });
    assert!(serde_json::from_value::<lineage::Review>(incomplete).is_err());
}

fn check_owner_membership(pr: &PullRequest, head: &str) {
    let org = Actor {
        login: "org".into(),
        kind: Some(ActorKind::Organization),
    };
    for (membership, accepted) in [
        (None, false),
        (Some("pending"), false),
        (Some("active"), true),
    ] {
        let mut replies = BTreeMap::new();
        if let Some(state) = membership {
            replies.insert(
                "orgs/org/memberships/owner".into(),
                json!({"role":"admin","state":state}),
            );
        }
        let result = fetch_grants(
            pr,
            head,
            Governance::Owner,
            &org,
            "org",
            "org/app",
            &ReviewApi::Fixture(replies),
        )
        .unwrap();
        assert_eq!(!result.is_empty(), accepted);
    }
}
