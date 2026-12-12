// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_eval::WindowReviews;
use serde_json::json;

use super::super::grants;
use super::*;

fn no_ancestry(_: &str, _: &str) -> bool {
    false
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
            "lastEditedAt":null, "submittedAt":"2026-12-11T05:30:59Z",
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
        ("/reviews/nodes/0/submittedAt", json!(null)),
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
            "lastEditedAt":null, "submittedAt":"2026-12-11T05:30:59Z",
            "commit":{"oid":reviewed}, "author":{"__typename":"User","login":"owner"}
        }]}
    });
    let check = |value: &serde_json::Value, scanned: &str| {
        let pr: PullRequest = serde_json::from_value(value.clone()).unwrap();
        let mut compared = false;
        let entries = grants(
            &pr,
            scanned,
            Governance::Owner,
            |actor| actor == "owner",
            |_, _| {
                compared = true;
                true
            },
        );
        assert!(!compared, "no ancestry check without tree evidence");
        entries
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

#[test]
fn owner_decision_follows_an_attested_equal_tree_squash() {
    let reviewed = "a".repeat(40);
    let base = "b".repeat(40);
    let integrated = "c".repeat(40);
    let descendant = "d".repeat(40);
    let moved_head = "e".repeat(40);
    let tree = "f".repeat(40);
    let entry = "1".repeat(64);
    let mut raw = json!({
        "headRefOid":moved_head, "baseRefName":"main", "merged":true,
        "mergedAt":"2026-12-11T06:08:14Z",
        "mergeCommit":{"oid":integrated,"tree":{"oid":tree},"parents":{"totalCount":1,"nodes":[{"oid":base}]}},
        "reviewDecision":null, "author":{"login":"owner"},
        "reviews":{"pageInfo":{"hasPreviousPage":false},"nodes":[{
            "state":"COMMENTED", "body":format!("ArchKeel-Window: {entry}"),
            "lastEditedAt":null, "submittedAt":"2026-12-11T05:30:59Z",
            "commit":{"oid":reviewed,"tree":{"oid":tree}}, "author":{"__typename":"User","login":"owner"}
        }]}
    });
    let check = |value: &serde_json::Value, scanned: &str| {
        let pr: PullRequest = serde_json::from_value(value.clone()).unwrap();
        grants(
            &pr,
            scanned,
            Governance::Owner,
            |actor| actor == "owner",
            |ancestor, current| ancestor == integrated && current == descendant,
        )
    };
    let expected = WindowReviews::from([(entry, ["owner".into()].into())]);
    assert_eq!(check(&raw, &integrated), expected);
    assert_eq!(check(&raw, &descendant), expected);

    let mut current_head = raw.clone();
    current_head["headRefOid"] = json!(descendant);
    assert_eq!(check(&current_head, &descendant), expected);
    let without_ancestry = |raw: &serde_json::Value| {
        let pr: PullRequest = serde_json::from_value(raw.clone()).unwrap();
        grants(
            &pr,
            &descendant,
            Governance::Owner,
            |actor| actor == "owner",
            no_ancestry,
        )
    };
    assert!(without_ancestry(&current_head).is_empty());
    current_head["reviews"]["nodes"][0]["submittedAt"] = json!("2026-12-11T06:08:14Z");
    assert!(check(&current_head, &descendant).is_empty());
    current_head["reviews"]["nodes"][0]["commit"] = json!({"oid":descendant});
    assert_eq!(without_ancestry(&current_head), expected);

    for source in [&base, &moved_head] {
        assert!(check(&raw, source).is_empty());
    }

    for (field, invalid) in [
        ("/merged", json!(false)),
        ("/mergedAt", json!(null)),
        ("/mergeCommit/tree", json!(null)),
        ("/mergeCommit/tree/oid", json!("not a tree")),
        ("/reviews/nodes/0/commit/tree", json!(null)),
        ("/reviews/nodes/0/commit/tree/oid", json!("2".repeat(40))),
        ("/reviews/nodes/0/commit/oid", json!(integrated)),
        ("/reviews/nodes/0/submittedAt", json!(null)),
        (
            "/reviews/nodes/0/submittedAt",
            json!("2026-12-11T06:08:14Z"),
        ),
        (
            "/reviews/nodes/0/submittedAt",
            json!("2026-12-11T06:08:15Z"),
        ),
        (
            "/reviews/nodes/0/submittedAt",
            json!("2026-12-11 05:30:59Z"),
        ),
        ("/reviews/nodes/0/author/login", json!("maintainer")),
        (
            "/reviews/nodes/0/lastEditedAt",
            json!("2026-12-11T05:32:00Z"),
        ),
    ] {
        let mut invalid_pr = raw.clone();
        *invalid_pr.pointer_mut(field).unwrap() = invalid;
        assert!(check(&invalid_pr, &integrated).is_empty(), "{field}");
        assert!(check(&invalid_pr, &descendant).is_empty(), "{field}");
    }

    let mut moved_review = raw["reviews"]["nodes"][0].clone();
    moved_review["commit"] = json!({"oid":moved_head, "tree":{"oid":"2".repeat(40)}});
    raw["reviews"]["nodes"]
        .as_array_mut()
        .unwrap()
        .push(moved_review);
    assert!(check(&raw, &integrated).is_empty());
}

#[test]
fn owner_pr_discovery_requires_a_unique_exact_integration() {
    let scanned = "a".repeat(40);
    let candidate = json!({
        "number":914, "merge_commit_sha":scanned, "merged_at":"2026-12-11T06:08:14Z",
        "base":{"repo":{"full_name":"rapiddweller/datamimic"}}
    });
    let mut open = candidate.clone();
    open["number"] = json!(917);
    open["merged_at"] = json!(null);
    let mut other_repo = candidate.clone();
    other_repo["base"]["repo"]["full_name"] = json!("fork/datamimic");
    let mut older_merge = candidate.clone();
    older_merge["merge_commit_sha"] = json!("b".repeat(40));
    let choose = |pages: serde_json::Value| {
        unique_integrating_pr(
            serde_json::from_value(pages).unwrap(),
            "rapiddweller/datamimic",
            &scanned,
        )
    };
    assert_eq!(choose(json!([open, other_repo, older_merge])), None);
    assert_eq!(
        choose(json!([open, other_repo, older_merge, candidate])),
        Some(914)
    );
    let mut ambiguous = candidate.clone();
    ambiguous["number"] = json!(915);
    assert_eq!(choose(json!([candidate, ambiguous])), None);
    let mut full_page = vec![older_merge; ASSOCIATED_PR_PAGE_SIZE - 1];
    full_page.push(candidate);
    assert_eq!(choose(json!(full_page)), None);
}

#[test]
fn owner_pr_discovery_only_replaces_an_absent_pr_number() {
    let mut queried = false;
    let mut must_not_discover = || {
        queried = true;
        Some(915)
    };
    assert_eq!(
        select_pull_request(Ok("914".into()), Governance::Owner, &mut must_not_discover),
        Some((914, false))
    );
    for invalid in ["", "invalid", "0"] {
        assert_eq!(
            select_pull_request(
                Ok(invalid.into()),
                Governance::Owner,
                &mut must_not_discover
            ),
            None
        );
    }
    assert_eq!(
        select_pull_request(
            Err(std::env::VarError::NotPresent),
            Governance::Independent,
            &mut must_not_discover
        ),
        None
    );
    assert!(!queried);
    assert_eq!(
        select_pull_request(
            Err(std::env::VarError::NotPresent),
            Governance::Owner,
            || Some(914)
        ),
        Some((914, true))
    );
}
