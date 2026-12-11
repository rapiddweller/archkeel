// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Resolve authenticated GitHub PR decisions for exact window entries. Eval still decides whether
//! each reviewed entry matches the observed operation.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use archkeel_collect::Scanned;
use archkeel_eval::WindowReviews;
use archkeel_facts::envelope::Dirty;
use serde::Deserialize;

const QUERY: &str = "
query($owner:String!,$repo:String!,$number:Int!) {
  repository(owner:$owner,name:$repo) {
    owner { __typename login }
    pullRequest(number:$number) {
      headRefOid baseRefName merged reviewDecision author { login }
      mergeCommit { oid parents(first:2) { totalCount nodes { oid } } }
      reviews(last:100) {
        pageInfo { hasPreviousPage }
        nodes { state body lastEditedAt commit { oid } author { __typename login } }
      }
    }
  }
}";

#[derive(Deserialize)]
struct GitHub {
    data: Data,
}

#[derive(Deserialize)]
struct Data {
    repository: Repository,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    owner: Actor,
    pull_request: PullRequest,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PullRequest {
    head_ref_oid: String,
    base_ref_name: String,
    merged: bool,
    merge_commit: Option<MergeCommit>,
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
struct Review {
    state: ReviewState,
    body: String,
    last_edited_at: Option<String>,
    commit: Option<Commit>,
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
struct MergeCommit {
    oid: String,
    parents: CommitNodes,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CommitNodes {
    total_count: usize,
    nodes: Vec<Commit>,
}

#[derive(Deserialize)]
struct CommitComparison {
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

impl CommitComparison {
    fn proves_descendant(&self, ancestor: &str) -> bool {
        self.status == ComparisonStatus::Ahead
            && self.base_commit.sha == ancestor
            && self.merge_base_commit.sha == ancestor
    }
}

#[derive(Deserialize)]
struct Actor {
    login: String,
    #[serde(rename = "__typename")]
    kind: Option<ActorKind>,
}

#[derive(Deserialize, PartialEq, Eq)]
enum ActorKind {
    User,
    Organization,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct BranchRule {
    #[serde(rename = "type")]
    kind: RuleKind,
    parameters: Option<RuleParameters>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum RuleKind {
    PullRequest,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct RuleParameters {
    required_approving_review_count: Option<u32>,
}

#[derive(Deserialize)]
struct Permission {
    permission: RepositoryPermission,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum RepositoryPermission {
    Admin,
    Maintain,
    Write,
    #[serde(other)]
    Other,
}

fn name(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
}

fn digest(value: &str, len: usize) -> bool {
    value.len() == len && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn gh<T: serde::de::DeserializeOwned>(args: &[&str]) -> Option<T> {
    let binary = [
        "/usr/bin/gh",
        "/usr/local/bin/gh",
        "/opt/homebrew/bin/gh",
        "C:/Program Files/GitHub CLI/gh.exe",
    ]
    .into_iter()
    .find(|binary| Path::new(binary).is_file())?;
    let result = Command::new(binary)
        .args(["api", "--hostname", "github.com"])
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .output()
        .ok()?;
    result
        .status
        .success()
        .then(|| serde_json::from_slice(&result.stdout).ok())
        .flatten()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Governance {
    Independent,
    Owner,
}

#[derive(Deserialize)]
struct Membership {
    role: MembershipRole,
    state: MembershipState,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum MembershipRole {
    Admin,
    #[serde(other)]
    Other,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum MembershipState {
    Active,
    #[serde(other)]
    Other,
}

fn is_owner(
    repo_owner: &Actor,
    reviewer: &str,
    membership: impl FnOnce() -> Option<Membership>,
) -> bool {
    match repo_owner.kind {
        Some(ActorKind::User) => reviewer.eq_ignore_ascii_case(&repo_owner.login),
        Some(ActorKind::Organization) => membership()
            .is_some_and(|m| m.role == MembershipRole::Admin && m.state == MembershipState::Active),
        _ => false,
    }
}

fn reviewed_head<'a>(
    pr: &'a PullRequest,
    scanned: &str,
    governance: Governance,
    descends_from: impl FnOnce(&str, &str) -> bool,
) -> Option<&'a str> {
    if governance == Governance::Independent || !pr.merged {
        return (pr.head_ref_oid == scanned).then_some(pr.head_ref_oid.as_str());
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
        [base]
            if digest(&pr.head_ref_oid, 40)
                && pr.head_ref_oid == scanned
                && merge.oid != scanned
                && base.oid != scanned =>
        {
            Some(pr.head_ref_oid.as_str())
        }
        // The second parent is fixed at integration. The PR's current head ref can move.
        [base, reviewed] if base.oid != reviewed.oid => {
            (reviewed.oid == scanned || merge.oid == scanned || descends_from(&merge.oid, scanned))
                .then_some(reviewed.oid.as_str())
        }
        _ => None,
    }
}

fn grants(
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
    let Some(head) = reviewed_head(pr, scanned, governance, descends_from) else {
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
            || (governance == Governance::Owner && review.last_edited_at.is_some())
            || review
                .commit
                .as_ref()
                .is_none_or(|commit| commit.oid != head)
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

fn github_repo(remote: &str) -> Option<(&str, &str)> {
    let path = remote
        .strip_prefix("https://github.com/")
        .or_else(|| remote.strip_prefix("git@github.com:"))?;
    let (owner, project) = path.strip_suffix(".git").unwrap_or(path).split_once('/')?;
    (name(owner) && name(project)).then_some((owner, project))
}

pub(crate) fn fetch(scan: &Scanned) -> Option<WindowReviews> {
    let governance = match std::env::var("ARCHKEEL_GITHUB_GOVERNANCE").as_deref() {
        Err(std::env::VarError::NotPresent) | Ok("independent") => Governance::Independent,
        Ok("owner") => Governance::Owner,
        _ => return None,
    };
    let number: u32 = std::env::var("ARCHKEEL_GITHUB_PR").ok()?.parse().ok()?;
    let source = &scan.reply.reply().facts.source;
    if number == 0 || source.dirty != Dirty::Known(false) || !digest(&source.git_head, 40) {
        return None;
    }
    let remote = scan.git_origin()?;
    let (owner, project) = github_repo(&remote)?;
    let repo = format!("{owner}/{project}");
    let result: GitHub = gh(&[
        "graphql",
        "-f",
        &format!("query={QUERY}"),
        "-f",
        &format!("owner={owner}"),
        "-f",
        &format!("repo={project}"),
        "-F",
        &format!("number={number}"),
    ])?;
    let Repository {
        owner: repo_owner,
        pull_request: pr,
    } = result.data.repository;
    if !repo_owner.login.eq_ignore_ascii_case(owner) {
        return None;
    }
    if governance == Governance::Owner {
        return Some(grants(
            &pr,
            &source.git_head,
            governance,
            |reviewer| {
                is_owner(&repo_owner, reviewer, || {
                    gh(&[&format!("orgs/{owner}/memberships/{reviewer}")])
                })
            },
            |integrated, scanned| {
                gh::<CommitComparison>(&[&format!(
                    "repos/{repo}/compare/{integrated}...{scanned}?per_page=1"
                )])
                .is_some_and(|comparison| comparison.proves_descendant(integrated))
            },
        ));
    }
    let base = pr
        .base_ref_name
        .bytes()
        .map(|b| format!("%{b:02X}"))
        .collect::<String>();
    let rules: Vec<BranchRule> = gh(&[&format!("repos/{repo}/rules/branches/{base}")])?;
    if !rules.iter().any(|rule| {
        rule.kind == RuleKind::PullRequest
            && rule
                .parameters
                .as_ref()
                .and_then(|p| p.required_approving_review_count)
                .unwrap_or(0)
                > 0
    }) {
        return None;
    }
    Some(grants(
        &pr,
        &source.git_head,
        governance,
        |actor| {
            gh::<Permission>(&[&format!("repos/{repo}/collaborators/{actor}/permission")])
                .is_some_and(|p| {
                    matches!(
                        p.permission,
                        RepositoryPermission::Admin
                            | RepositoryPermission::Maintain
                            | RepositoryPermission::Write
                    )
                })
        },
        |_, _| false,
    ))
}

#[cfg(test)]
#[path = "github_window_reviews_tests.rs"]
mod tests;
