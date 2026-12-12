// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind owner reviews to GitHub-attested commits and source trees.

use archkeel_eval::WindowReviews;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PullRequest {
    head_ref_oid: String,
    pub(super) base_ref_name: String,
    pub(super) merged: bool,
    merged_at: Option<String>,
    pub(super) merge_commit: Option<MergeCommit>,
    review_decision: Option<ReviewState>,
    author: Actor,
    reviews: Reviews,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reviews {
    page_info: PageInfo,
    nodes: Vec<Review>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageInfo {
    has_previous_page: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Review {
    state: ReviewState,
    body: String,
    // Only an explicit null confirms that GitHub reports no edit.
    #[serde(deserialize_with = "Option::deserialize")]
    last_edited_at: Option<String>,
    submitted_at: Option<String>,
    commit: Option<ReviewCommit>,
    author: Option<Actor>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum ReviewState {
    Approved,
    ChangesRequested,
    Commented,
    Dismissed,
    Pending,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct Commit {
    oid: String,
}

#[derive(Deserialize)]
struct ReviewCommit {
    oid: String,
    tree: Option<Tree>,
}

#[derive(Deserialize)]
struct Tree {
    oid: String,
}

#[derive(Deserialize)]
pub(super) struct MergeCommit {
    pub(super) oid: String,
    tree: Option<Tree>,
    parents: CommitNodes,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CommitNodes {
    total_count: usize,
    nodes: Vec<Commit>,
}

#[derive(Deserialize)]
pub(super) struct Actor {
    pub(super) login: String,
    #[serde(rename = "__typename")]
    pub(super) kind: Option<ActorKind>,
}

#[derive(Deserialize, PartialEq, Eq)]
pub(super) enum ActorKind {
    User,
    Organization,
    #[serde(other)]
    Other,
}

pub(super) fn name(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
}

pub(super) fn digest(value: &str, len: usize) -> bool {
    value.len() == len && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Governance {
    Independent,
    Owner,
}

pub(super) fn grants(
    pr: &PullRequest,
    scanned: &str,
    governance: Governance,
    authorized: impl Fn(&str) -> bool,
    descends_from: impl FnOnce(&str, &str) -> bool,
) -> WindowReviews {
    if (governance == Governance::Independent && pr.review_decision != Some(ReviewState::Approved))
        || pr.reviews.page_info.has_previous_page
    {
        return WindowReviews::new();
    }
    let Some(scope) = review_scope(pr, scanned, governance, descends_from) else {
        return WindowReviews::new();
    };
    let mut latest = BTreeMap::new();
    for review in &pr.reviews.nodes {
        if let Some(actor) = review.author.as_ref().filter(|actor| {
            actor.kind == Some(ActorKind::User)
                && name(&actor.login)
                && (governance == Governance::Owner
                    || !actor.login.eq_ignore_ascii_case(&pr.author.login))
        }) {
            if review.state != ReviewState::Pending
                && (governance == Governance::Owner || review.state != ReviewState::Commented)
            {
                latest.insert(actor.login.to_ascii_lowercase(), review);
            }
        }
    }
    let mut entries = WindowReviews::new();
    let required_state = match governance {
        Governance::Independent => ReviewState::Approved,
        Governance::Owner => ReviewState::Commented,
    };
    for (actor, review) in latest {
        if review.state != required_state
            || review.last_edited_at.is_some()
            || !scope.matches(review)
        {
            continue;
        }
        let digests: Vec<_> = review
            .body
            .lines()
            .filter_map(|line| line.strip_prefix("ArchKeel-Window: "))
            .filter(|value| digest(value, 64))
            .collect();
        if !digests.is_empty() && authorized(&actor) {
            for digest in digests {
                entries
                    .entry(digest.to_owned())
                    .or_default()
                    .insert(actor.clone());
            }
        }
    }
    entries
}

pub(super) const ASSOCIATED_PR_PAGE_SIZE: usize = 100;

#[derive(Deserialize)]
pub(super) struct CommitComparison {
    status: ComparisonStatus,
    base_commit: ComparedCommit,
    merge_base_commit: ComparedCommit,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum ComparisonStatus {
    Ahead,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct ComparedCommit {
    sha: String,
}

#[derive(Deserialize)]
pub(super) struct AssociatedPullRequest {
    number: u32,
    merge_commit_sha: Option<String>,
    merged_at: Option<String>,
    base: Option<PullRequestBase>,
}

#[derive(Deserialize)]
struct PullRequestBase {
    repo: Option<NamedRepository>,
}

#[derive(Deserialize)]
struct NamedRepository {
    full_name: String,
}

impl CommitComparison {
    pub(super) fn proves_descendant(&self, ancestor: &str) -> bool {
        self.status == ComparisonStatus::Ahead
            && self.base_commit.sha == ancestor
            && self.merge_base_commit.sha == ancestor
    }
}

enum ReviewScope<'a> {
    ExactCommit(&'a str),
    IntegratedTree {
        exact_commit: Option<&'a str>,
        tree: &'a str,
        integration: &'a str,
        merged_at: &'a str,
    },
}

impl ReviewScope<'_> {
    fn matches(&self, review: &Review) -> bool {
        let (Some(commit), Some(submitted)) = (
            &review.commit,
            review.submitted_at.as_deref().and_then(github_utc),
        ) else {
            return false;
        };
        match self {
            Self::ExactCommit(oid) => commit.oid == *oid,
            Self::IntegratedTree {
                exact_commit,
                tree,
                integration,
                merged_at,
            } => {
                *exact_commit == Some(commit.oid.as_str())
                    || (digest(&commit.oid, 40)
                        && commit.oid != *integration
                        && commit.tree.as_ref().is_some_and(|found| found.oid == *tree)
                        && submitted < *merged_at)
            }
        }
    }
}

fn github_utc(value: &str) -> Option<&str> {
    // GitHub's DateTime scalar supplies UTC dates. Only compare the fixed-width form.
    (value.len() == 20
        && value.bytes().enumerate().all(|(index, byte)| match index {
            4 | 7 => byte == b'-',
            10 => byte == b'T',
            13 | 16 => byte == b':',
            19 => byte == b'Z',
            _ => byte.is_ascii_digit(),
        }))
    .then_some(value)
}

fn review_scope<'a>(
    pr: &'a PullRequest,
    scanned: &str,
    governance: Governance,
    descends_from: impl FnOnce(&str, &str) -> bool,
) -> Option<ReviewScope<'a>> {
    if governance == Governance::Independent || !pr.merged {
        return (pr.head_ref_oid == scanned).then_some(ReviewScope::ExactCommit(&pr.head_ref_oid));
    }

    let merge = pr.merge_commit.as_ref()?;
    let parents = merge.parents.nodes.as_slice();
    if merge.parents.total_count != parents.len()
        || !digest(&merge.oid, 40)
        || parents
            .iter()
            .any(|parent| !digest(&parent.oid, 40) || parent.oid == merge.oid)
    {
        return None;
    }
    match parents {
        [base] => {
            let exact = (digest(&pr.head_ref_oid, 40)
                && pr.head_ref_oid == scanned
                && merge.oid != scanned
                && base.oid != scanned)
                .then_some(pr.head_ref_oid.as_str());
            let tree = merge.tree.as_ref().filter(|tree| digest(&tree.oid, 40));
            let merged_at = pr.merged_at.as_deref().and_then(github_utc);
            if let (Some(tree), Some(merged_at)) = (tree, merged_at) {
                if merge.oid == scanned || descends_from(&merge.oid, scanned) {
                    return Some(ReviewScope::IntegratedTree {
                        exact_commit: exact,
                        tree: &tree.oid,
                        integration: &merge.oid,
                        merged_at,
                    });
                }
            }
            exact.map(ReviewScope::ExactCommit)
        }
        // The second parent is fixed at integration. The PR's current head ref can move.
        [base, reviewed] if base.oid != reviewed.oid => {
            (reviewed.oid == scanned || merge.oid == scanned || descends_from(&merge.oid, scanned))
                .then_some(ReviewScope::ExactCommit(&reviewed.oid))
        }
        _ => None,
    }
}

pub(super) fn unique_integrating_pr(
    associated: Vec<AssociatedPullRequest>,
    repo: &str,
    scanned: &str,
) -> Option<u32> {
    // A full first page cannot establish that the matching PR is unique.
    if associated.len() >= ASSOCIATED_PR_PAGE_SIZE {
        return None;
    }
    let mut candidates = associated.into_iter().filter(|pr| {
        pr.number != 0
            && pr.merge_commit_sha.as_deref() == Some(scanned)
            && pr.merged_at.is_some()
            && pr
                .base
                .as_ref()
                .and_then(|base| base.repo.as_ref())
                .is_some_and(|base| base.full_name.eq_ignore_ascii_case(repo))
    });
    let number = candidates.next()?.number;
    candidates.next().is_none().then_some(number)
}

pub(super) fn select_pull_request(
    explicit: Result<String, std::env::VarError>,
    governance: Governance,
    discover: impl FnOnce() -> Option<u32>,
) -> Option<(u32, bool)> {
    match explicit {
        Ok(value) => value
            .parse()
            .ok()
            .filter(|number| *number != 0)
            .map(|number| (number, false)),
        Err(std::env::VarError::NotPresent) if governance == Governance::Owner => {
            discover().map(|number| (number, true))
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "github_window_reviews_lineage_tests.rs"]
mod tests;
