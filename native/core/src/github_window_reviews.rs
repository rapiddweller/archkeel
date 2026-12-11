// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Resolve authenticated protected PR reviews for exact window entries. Eval still decides whether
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
    pullRequest(number:$number) {
      headRefOid baseRefName reviewDecision author { login }
      reviews(last:100) {
        pageInfo { hasPreviousPage }
        nodes { state body commit { oid } author { __typename login } }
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
    pull_request: PullRequest,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PullRequest {
    head_ref_oid: String,
    base_ref_name: String,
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
struct Review {
    state: ReviewState,
    body: String,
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
struct Actor {
    login: String,
    #[serde(rename = "__typename")]
    kind: Option<ActorKind>,
}

#[derive(Deserialize, PartialEq, Eq)]
enum ActorKind {
    User,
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

fn grants(pr: &PullRequest, head: &str, authorized: impl Fn(&str) -> bool) -> WindowReviews {
    if pr.head_ref_oid != head
        || pr.review_decision != Some(ReviewState::Approved)
        || pr.reviews.page_info.has_previous_page
    {
        return WindowReviews::new();
    }
    let mut latest = BTreeMap::new();
    for review in &pr.reviews.nodes {
        if let Some(actor) = review.author.as_ref().filter(|actor| {
            actor.kind == Some(ActorKind::User)
                && name(&actor.login)
                && !actor.login.eq_ignore_ascii_case(&pr.author.login)
        }) {
            if !matches!(review.state, ReviewState::Commented | ReviewState::Pending) {
                latest.insert(actor.login.to_ascii_lowercase(), review);
            }
        }
    }
    let mut entries = WindowReviews::new();
    for (actor, review) in latest {
        if review.state != ReviewState::Approved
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
    let pr = result.data.repository.pull_request;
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
    Some(grants(&pr, &source.git_head, |actor| {
        gh::<Permission>(&[&format!("repos/{repo}/collaborators/{actor}/permission")]).is_some_and(
            |p| {
                matches!(
                    p.permission,
                    RepositoryPermission::Admin
                        | RepositoryPermission::Maintain
                        | RepositoryPermission::Write
                )
            },
        )
    }))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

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
    fn protected_reviews_bind_only_the_current_exact_entry() {
        let head = "a".repeat(40);
        let entry = "b".repeat(64);
        let review = json!({
            "state":"APPROVED", "body":format!("Reviewed.\nArchKeel-Window: {entry}"),
            "commit":{"oid":head}, "author":{"__typename":"User","login":"reviewer"}
        });
        let mut pr = json!({
            "headRefOid":head, "baseRefName":"main", "reviewDecision":"APPROVED",
            "author":{"login":"writer"},
            "reviews":{"pageInfo":{"hasPreviousPage":false},"nodes":[review]}
        });
        let read = |value: &serde_json::Value| {
            serde_json::from_value::<PullRequest>(value.clone()).unwrap()
        };
        let authorize = |actor: &str| actor == "reviewer";
        assert_eq!(
            grants(&read(&pr), &head, authorize),
            WindowReviews::from([(entry, ["reviewer".to_owned()].into())])
        );
        assert!(grants(&read(&pr), &"c".repeat(40), authorize).is_empty());
        assert!(grants(&read(&pr), &head, |_| false).is_empty());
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
                grants(&read(&altered), &head, authorize).is_empty(),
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
        let simultaneous = grants(&read(&combined), &head, |_| true);
        assert!(simultaneous.values().any(|reviewers| reviewers.len() == 2));
        let mut revoked = review;
        revoked["state"] = json!("CHANGES_REQUESTED");
        pr["reviews"]["nodes"].as_array_mut().unwrap().push(revoked);
        assert!(grants(&read(&pr), &head, authorize).is_empty());
    }
}
