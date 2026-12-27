// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Challenge exact and class approvals with missing or changed review evidence.

use super::*;
use archkeel_contract::window_patterns::OperationWitness;
use archkeel_facts::data::RuntimeWitness;
use archkeel_facts::identity::sha256_hex;
use serde_json::json;

#[test]
fn observed_approvals_do_not_qualify_an_independent_verdict() {
    let mut approvals = WindowApprovals::default();
    approvals.applied.insert(
        "approved".to_owned(),
        WindowDecision {
            premise_id: "P".to_owned(),
            decided_by: DecidedBy::Architect,
            authored_by: DecidedBy::Agent,
            approved_by: "Reviewer".to_owned(),
            pattern_id: "APPROVAL".to_owned(),
        },
    );
    let result = crate::decide::RuleResult::new(crate::decide::Conformity::Pass)
        .linked(&approvals, vec!["approved".to_owned(), "open".to_owned()]);
    assert_eq!(result.conformity(), crate::decide::Conformity::Pass);
    assert_eq!(result.windows(), ["open"]);
    assert!(result.premises().is_empty());
    assert!(result.holds().is_empty());
    assert!(approvals.get("approved").is_some());
}

#[test]
fn only_a_unique_operation_with_the_reviewed_effect_is_approved() -> Result<(), String> {
    let anchor = "a".repeat(64);
    let digest = "d".repeat(64);
    let path = "src/start.py";
    let caller = "run";
    let mut raw = json!({
        "id": "APPROVAL", "premise_id": "P", "window_kind": "python_runtime",
        "site": {"path": path, "caller": caller,
            "witness": {"exact_operation": {"anchor": anchor, "digest": digest}}},
        "decided_by": "architect", "authored_by": "agent", "approved_by": "Reviewer",
        "rationale": "Review this exact operation."
    });
    raw.sort_all_objects();
    raw["entry_digest"] = json!(sha256_hex(
        &serde_json::to_vec(&raw).map_err(|why| why.to_string())?
    ));
    let entry: WindowPattern =
        serde_json::from_value(raw.clone()).map_err(|why| why.to_string())?;
    let entries = [&entry];
    let site = |ambiguous, digest| RuntimeSite {
        path: path.to_owned(),
        caller: caller.to_owned(),
        witness: RuntimeWitness::ExactOperation {
            anchor: anchor.clone(),
            digest,
        },
        ambiguous,
    };
    let mut found = WindowApprovals::default();
    let trusted = WindowReviews::new(
        "c".repeat(40),
        BTreeMap::from([(entry.entry_digest.clone(), ["reviewer".to_owned()].into())]),
        BTreeMap::new(),
    );
    found.match_window(
        "authorized",
        &site(false, digest.clone()),
        false,
        &entries,
        Some(&trusted),
    );
    let decision = found.get("authorized").ok_or("missing approved decision")?;
    assert_eq!(decision.premise_id, "P");
    for (start, expected) in [
        (crate::Conformity::Pass, crate::Conformity::ConditionalPass),
        (crate::Conformity::Unknown, crate::Conformity::Unknown),
        (crate::Conformity::Fail, crate::Conformity::Fail),
    ] {
        let rule = crate::decide::RuleResult::new(start).approved([decision]);
        assert_eq!(rule.conformity(), expected);
    }
    reject_missing_stale_and_ambiguous(&entry, &site, &digest, &trusted);
    forged_approvals_do_not_apply(raw, &entry, &site, &digest)?;
    Ok(())
}

fn reject_missing_stale_and_ambiguous(
    entry: &WindowPattern,
    site: &impl Fn(bool, String) -> RuntimeSite,
    digest: &str,
    trusted: &WindowReviews,
) {
    let mut found = WindowApprovals::default();
    let wrong = WindowReviews::new(
        String::new(),
        BTreeMap::from([(
            entry.entry_digest.clone(),
            ["someone-else".to_owned()].into(),
        )]),
        BTreeMap::new(),
    );
    let mut stale = entry.clone();
    stale.entry_digest = "0".repeat(64);
    let changed = "e".repeat(64);
    use ApprovalRejection::{
        AmbiguousOperation, DigestChanged, HumanAuthorizationMissing, WitnessChanged,
    };
    for (id, observed, ambiguous, candidate, reviews, reason) in [
        (
            "missing",
            digest,
            false,
            entry,
            None,
            HumanAuthorizationMissing,
        ),
        (
            "wrong-reviewer",
            digest,
            false,
            entry,
            Some(&wrong),
            HumanAuthorizationMissing,
        ),
        (
            "first-copy",
            digest,
            true,
            entry,
            Some(trusted),
            AmbiguousOperation,
        ),
        (
            "second-copy",
            digest,
            true,
            entry,
            Some(trusted),
            AmbiguousOperation,
        ),
        (
            "changed-on-integration",
            &changed,
            false,
            entry,
            Some(trusted),
            WitnessChanged,
        ),
        ("stale", digest, false, &stale, Some(trusted), DigestChanged),
        (
            "ambiguous-stale",
            &changed,
            true,
            &stale,
            Some(trusted),
            AmbiguousOperation,
        ),
        (
            "changed-stale",
            &changed,
            false,
            &stale,
            Some(trusted),
            WitnessChanged,
        ),
    ] {
        found.match_window(
            id,
            &site(ambiguous, observed.to_owned()),
            ambiguous,
            &[candidate],
            reviews,
        );
        assert!(found.get(id).is_none());
        assert_eq!(found.rejected(id)[0].reason, reason);
        let result = crate::decide::RuleResult::new(crate::Conformity::Fail)
            .linked(&found, vec![id.to_owned()]);
        assert_eq!(result.windows(), [id]);
        assert!(result.premises().is_empty());
        assert_eq!(result.conformity(), crate::Conformity::Fail);
    }
    assert_eq!(
        serde_json::to_value(HumanAuthorizationMissing).unwrap(),
        "human_authorization_missing"
    );
}

fn forged_approvals_do_not_apply(
    mut raw: serde_json::Value,
    entry: &WindowPattern,
    site: &impl Fn(bool, String) -> RuntimeSite,
    digest: &str,
) -> Result<(), String> {
    let mut found = WindowApprovals::default();
    raw["id"] = json!("FORGED-HUMAN");
    raw["approved_by"] = json!("Independent human architect");
    raw["authored_by"] = json!("architect");
    raw["decided_by"] = json!("architect");
    raw.as_object_mut()
        .ok_or("pattern object")?
        .remove("entry_digest");
    raw.sort_all_objects();
    raw["entry_digest"] = json!(sha256_hex(
        &serde_json::to_vec(&raw).map_err(|why| why.to_string())?
    ));
    let forged: WindowPattern =
        serde_json::from_value(raw.clone()).map_err(|why| why.to_string())?;
    found.match_window(
        "forged",
        &site(false, digest.to_owned()),
        false,
        &[&forged],
        None,
    );
    assert!(found.get("forged").is_none());
    assert_eq!(
        found.rejected("forged")[0].reason,
        ApprovalRejection::HumanAuthorizationMissing
    );
    found.match_window(
        "multiple",
        &site(false, digest.to_owned()),
        false,
        &[entry, &forged],
        None,
    );
    assert!(found.get("multiple").is_none());
    assert_eq!(
        found
            .rejected("multiple")
            .iter()
            .map(|item| item.reason)
            .collect::<Vec<_>>(),
        vec![ApprovalRejection::AmbiguousOperation; 2]
    );
    raw["site"]["witness"]["exact_operation"]["digest"] = json!("f".repeat(64));
    raw.as_object_mut()
        .ok_or("pattern object")?
        .remove("entry_digest");
    raw.sort_all_objects();
    raw["entry_digest"] = json!(sha256_hex(
        &serde_json::to_vec(&raw).map_err(|why| why.to_string())?
    ));
    let other: WindowPattern = serde_json::from_value(raw).map_err(|why| why.to_string())?;
    found.match_window(
        "same-key",
        &site(false, digest.to_owned()),
        false,
        &[entry, &other],
        None,
    );
    assert!(found.get("same-key").is_none());
    assert_eq!(
        found
            .rejected("same-key")
            .iter()
            .map(|item| item.reason)
            .collect::<Vec<_>>(),
        vec![ApprovalRejection::AmbiguousOperation; 2]
    );
    Ok(())
}

fn writer(letter: char) -> ReviewedSite {
    ReviewedSite {
        path: format!("src/{letter}.py"),
        caller: format!("app.{letter}"),
        witness: OperationWitness::PythonWriter {
            anchor: letter.to_string().repeat(64),
            statement: "self.field = value".to_owned(),
            modules: vec![],
        },
    }
}

fn reviewed_class(
    sites: Vec<ReviewedSite>,
    excluded: Vec<ReviewedSite>,
) -> (WindowPattern, WindowReviews) {
    let class = WindowClass::own_state("io".to_owned(), sites, excluded).unwrap();
    let mut raw = json!({
        "id":"WRITES", "premise_id":"P", "window_kind":"python_writer", "site":class,
        "decided_by":"architect", "authored_by":"agent", "approved_by":"Reviewer",
        "rationale":"The listed writes stay on the receiver."
    });
    raw.sort_all_objects();
    raw["entry_digest"] = json!(sha256_hex(&serde_json::to_vec(&raw).unwrap()));
    let entry: WindowPattern = serde_json::from_value(raw).unwrap();
    let trusted = WindowReviews::new(
        "c".repeat(40),
        BTreeMap::from([(entry.entry_digest.clone(), ["reviewer".to_owned()].into())]),
        BTreeMap::new(),
    );
    (entry, trusted)
}

#[test]
fn a_review_applies_to_the_complete_class_or_to_none_of_it() -> Result<(), String> {
    let a = writer('a');
    let b = writer('b');
    let c = writer('c');
    let (entry, trusted) = reviewed_class(vec![a.clone(), b.clone()], vec![]);
    let decide = |members: Vec<(ReviewedSite, &str)>, complete, reviewed: bool, ambiguous| {
        let mut found = WindowApprovals::default();
        found.match_class(
            "io",
            entry.window_kind,
            Group {
                entries: vec![&entry],
                members,
                overlap: ambiguous,
                ..Group::default()
            },
            complete,
            reviewed.then_some(&trusted),
        );
        found
    };
    let both = vec![(b.clone(), "B"), (a.clone(), "A")];
    let approved = decide(both.clone(), true, true, false);
    assert_eq!(approved.classes()[0].ids, ["A", "B"]);
    for id in ["A", "B"] {
        assert_eq!(approved.get(id).unwrap().pattern_id, "WRITES");
        assert_eq!(approved.get(id).unwrap().premise_id, "P");
    }
    for (complete, reviewed, ambiguous, reason) in [
        (
            true,
            false,
            false,
            ApprovalRejection::HumanAuthorizationMissing,
        ),
        (false, true, false, ApprovalRejection::IncompleteInventory),
        (true, true, true, ApprovalRejection::AmbiguousOperation),
    ] {
        let result = decide(both.clone(), complete, reviewed, ambiguous);
        assert!(result.applied.is_empty());
        assert_eq!(result.rejected("A")[0].reason, reason);
        assert_eq!(result.rejected("B")[0].reason, reason);
    }
    let mut changed = b.clone();
    let OperationWitness::PythonWriter { statement, .. } = &mut changed.witness else {
        return Err("expected a Python writer".to_owned());
    };
    statement.push_str(" + 1");
    let mut added = both;
    added.push((c.clone(), "C"));
    for (members, added, removed) in [
        (added, vec![c], vec![]),
        (vec![(a.clone(), "A")], vec![], vec![b.clone()]),
        (
            vec![(a.clone(), "A"), (changed.clone(), "B")],
            vec![changed],
            vec![b.clone()],
        ),
        (vec![], vec![], vec![a, b]),
    ] {
        let count = members.len();
        let result = decide(members, true, true, false);
        assert!(result.applied.is_empty());
        assert_eq!(result.rejected.len(), count);
        assert!(result
            .rejected
            .values()
            .all(|r| r[0].reason == ApprovalRejection::ClassChanged));
        let delta = result.delta("WRITES").unwrap();
        assert_eq!(delta.added, added);
        assert_eq!(delta.removed, removed);
    }
    Ok(())
}

#[test]
fn exclusions_stay_open_and_both_transitions_invalidate_the_review() {
    let a = writer('a');
    let b = writer('b');
    let (unique, first) = reviewed_class(vec![a.clone(), b.clone()], vec![]);
    let (mixed, second) = reviewed_class(vec![a.clone()], vec![b.clone(), b.clone()]);
    let run = |entry: &WindowPattern, reviews: &WindowReviews, copies: usize| {
        let mut group = Group {
            entries: vec![entry],
            ..Group::default()
        };
        group.observe(a.clone(), "A", false);
        for id in ["B", "C", "D"].into_iter().take(copies) {
            group.observe(b.clone(), id, copies > 1);
        }
        let mut found = WindowApprovals::default();
        found.match_class("io", entry.window_kind, group, true, Some(reviews));
        found
    };
    let approved = run(&mixed, &second, 2);
    check_mixed_class(&approved);
    let copied = run(&unique, &first, 2);
    let restored = run(&mixed, &second, 1);
    let third = run(&mixed, &second, 3);
    for stale in [&copied, &restored, &third] {
        assert!(stale.applied.is_empty());
        assert_eq!(
            stale.rejected("A")[0].reason,
            ApprovalRejection::ClassChanged
        );
    }
    assert_eq!(copied.delta("WRITES").unwrap().newly_excluded.len(), 2);
    assert_eq!(
        restored.delta("WRITES").unwrap().no_longer_excluded.len(),
        2
    );
    assert_ne!(
        third.classes()[0].set_digest,
        approved.classes()[0].set_digest
    );
    assert!(run(&unique, &second, 1).applied.is_empty());
    assert_eq!(run(&unique, &first, 1).applied.len(), 2);
    assert_eq!(third.delta("WRITES").unwrap().newly_excluded, [b]);
}

fn check_mixed_class(approved: &WindowApprovals) {
    assert_eq!(approved.get("A").unwrap().pattern_id, "WRITES");
    assert_eq!(approved.classes()[0].ids, ["A"]);
    assert_eq!(approved.classes()[0].excluded_ids, ["B", "C"]);
    for id in ["B", "C"] {
        assert!(approved.get(id).is_none());
        assert_eq!(
            approved.rejected(id)[0].reason,
            ApprovalRejection::AmbiguousOperation
        );
    }
}
