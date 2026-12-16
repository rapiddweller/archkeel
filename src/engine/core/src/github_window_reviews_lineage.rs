// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind owner reviews to GitHub-attested commits and source trees.

use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PullRequest {
    head_ref_oid: String,
    base_ref_oid: Option<String>,
    closed: Option<bool>,
    potential_merge_commit: Option<MergeCommit>,
    pub(super) base_ref_name: String,
    pub(super) merged: bool,
    merged_at: Option<String>,
    pub(super) merge_commit: Option<MergeCommit>,
    pub(super) review_decision: Option<ReviewState>,
    pub(super) author: Actor,
    pub(super) reviews: Reviews,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Reviews {
    pub(super) page_info: PageInfo,
    pub(super) nodes: Vec<Review>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PageInfo {
    pub(super) has_previous_page: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Review {
    pub(super) state: ReviewState,
    pub(super) body: String,
    // Only an explicit null confirms that GitHub reports no edit.
    #[serde(deserialize_with = "Option::deserialize")]
    pub(super) last_edited_at: Option<String>,
    submitted_at: Option<String>,
    commit: Option<ReviewCommit>,
    pub(super) author: Option<Actor>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(super) enum ReviewState {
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

pub(super) const ASSOCIATED_PR_PAGE_SIZE: usize = 100;

#[derive(Deserialize)]
pub(super) struct CommitComparison {
    status: ComparisonStatus,
    base_commit: GitCommitId,
    merge_base_commit: GitCommitId,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum ComparisonStatus {
    Ahead,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct GitCommitId {
    sha: String,
}

#[derive(Deserialize)]
pub(super) struct PreviewCommit {
    sha: String,
    parents: [GitCommitId; 2],
}

impl PreviewCommit {
    pub(super) fn head(&self, scanned: &str) -> Option<&str> {
        let [_, head] = &self.parents;
        (self.sha == scanned && digest(&head.sha, 40)).then_some(&head.sha)
    }
}

#[derive(Deserialize)]
pub(super) struct AssociatedPullRequest {
    number: u32,
    merge_commit_sha: Option<String>,
    merged_at: Option<String>,
    base: Option<PullRequestBase>,
    state: Option<PullState>,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum PullState {
    Open,
    #[serde(other)]
    Other,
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

pub(super) enum ReviewScope<'a> {
    ExactCommit(&'a str),
    IntegratedTree {
        exact_commit: Option<&'a str>,
        tree: &'a str,
        integration: &'a str,
        merged_at: &'a str,
    },
}

impl ReviewScope<'_> {
    pub(super) fn matches(&self, review: &Review) -> bool {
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

pub(super) enum ScopeChoice<'a> {
    Known(ReviewScope<'a>),
    Compare {
        integrated: &'a str,
        if_descendant: ReviewScope<'a>,
        otherwise: Option<ReviewScope<'a>>,
    },
}

impl<'a> ScopeChoice<'a> {
    pub(super) fn resolve(self, comparison: Option<&CommitComparison>) -> Option<ReviewScope<'a>> {
        match self {
            Self::Known(scope) => Some(scope),
            Self::Compare {
                integrated,
                if_descendant,
                otherwise,
            } => {
                if comparison.is_some_and(|evidence| evidence.proves_descendant(integrated)) {
                    Some(if_descendant)
                } else {
                    otherwise
                }
            }
        }
    }
}

impl PullRequest {
    pub(super) fn is_current_preview(&self, scanned: &str) -> bool {
        let Some(preview) = &self.potential_merge_commit else {
            return false;
        };
        let [base, head] = preview.parents.nodes.as_slice() else {
            return false;
        };
        !self.merged
            && self.closed == Some(false)
            && preview.oid == scanned
            && preview.parents.total_count == 2
            && digest(&base.oid, 40)
            && digest(&head.oid, 40)
            && base.oid != head.oid
            && base.oid != scanned
            && head.oid != scanned
            && self.base_ref_oid.as_ref() == Some(&base.oid)
            && self.head_ref_oid == head.oid
    }
}

pub(super) fn review_scope<'a>(
    pr: &'a PullRequest,
    scanned: &str,
    governance: Governance,
) -> Option<ScopeChoice<'a>> {
    if governance == Governance::Independent || !pr.merged {
        return (pr.head_ref_oid == scanned
            || (governance == Governance::Owner && pr.is_current_preview(scanned)))
        .then_some(ScopeChoice::Known(ReviewScope::ExactCommit(
            &pr.head_ref_oid,
        )));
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
        [base] => one_parent_scope(pr, merge, base, scanned),
        // The second parent is fixed at integration. The PR's current head ref can move.
        [base, reviewed] if base.oid != reviewed.oid => {
            let scope = ReviewScope::ExactCommit(&reviewed.oid);
            if reviewed.oid == scanned || merge.oid == scanned {
                Some(ScopeChoice::Known(scope))
            } else {
                Some(ScopeChoice::Compare {
                    integrated: &merge.oid,
                    if_descendant: scope,
                    otherwise: None,
                })
            }
        }
        _ => None,
    }
}

fn one_parent_scope<'a>(
    pr: &'a PullRequest,
    merge: &'a MergeCommit,
    base: &Commit,
    scanned: &str,
) -> Option<ScopeChoice<'a>> {
    let exact = (digest(&pr.head_ref_oid, 40)
        && pr.head_ref_oid == scanned
        && merge.oid != scanned
        && base.oid != scanned)
        .then_some(pr.head_ref_oid.as_str());
    let tree = merge.tree.as_ref().filter(|tree| digest(&tree.oid, 40));
    let merged_at = pr.merged_at.as_deref().and_then(github_utc);
    let (Some(tree), Some(merged_at)) = (tree, merged_at) else {
        return exact.map(|oid| ScopeChoice::Known(ReviewScope::ExactCommit(oid)));
    };
    let scope = ReviewScope::IntegratedTree {
        exact_commit: exact,
        tree: &tree.oid,
        integration: &merge.oid,
        merged_at,
    };
    if merge.oid == scanned {
        Some(ScopeChoice::Known(scope))
    } else {
        Some(ScopeChoice::Compare {
            integrated: &merge.oid,
            if_descendant: scope,
            otherwise: exact.map(ReviewScope::ExactCommit),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Integration {
    Merged,
    Preview,
}

pub(super) fn unique_integrating_pr(
    associated: Vec<AssociatedPullRequest>,
    repo: &str,
    scanned: &str,
    integration: Integration,
) -> Option<u32> {
    // A full first page cannot establish that the matching PR is unique.
    if associated.len() >= ASSOCIATED_PR_PAGE_SIZE {
        return None;
    }
    let mut candidates = associated.into_iter().filter(|pr| {
        pr.number != 0
            && pr.merge_commit_sha.as_deref() == Some(scanned)
            && match integration {
                Integration::Merged => pr.merged_at.is_some(),
                Integration::Preview => pr.merged_at.is_none() && pr.state == Some(PullState::Open),
            }
            && pr
                .base
                .as_ref()
                .and_then(|base| base.repo.as_ref())
                .is_some_and(|base| base.full_name.eq_ignore_ascii_case(repo))
    });
    let number = candidates.next()?.number;
    candidates.next().is_none().then_some(number)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum PullRequestChoice {
    Explicit(u32),
    DiscoverIntegration,
}

pub(super) fn select_pull_request(
    explicit: Result<String, std::env::VarError>,
    governance: Governance,
) -> Option<PullRequestChoice> {
    match explicit {
        Ok(value) => value
            .parse()
            .ok()
            .filter(|number| *number != 0)
            .map(PullRequestChoice::Explicit),
        Err(std::env::VarError::NotPresent) if governance == Governance::Owner => {
            Some(PullRequestChoice::DiscoverIntegration)
        }
        _ => None,
    }
}
