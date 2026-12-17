// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Resolve authenticated GitHub PR decisions for windows and external users. Eval still decides whether
//! each reviewed entry matches the observed operation.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use archkeel_eval::WindowReviews;
use archkeel_facts::envelope::Dirty;
use archkeel_runner::Scanned;
use serde::Deserialize;

#[path = "github_window_reviews_lineage.rs"]
mod lineage;

use lineage::{
    digest, name, review_scope, select_pull_request, unique_integrating_pr, Actor, ActorKind,
    Governance, Integration, PullRequest, PullRequestChoice, ReviewScope, ReviewState, ScopeChoice,
    ASSOCIATED_PR_PAGE_SIZE,
};

const QUERY: &str = "
query($owner:String!,$repo:String!,$number:Int!) {
  repository(owner:$owner,name:$repo) {
    owner { __typename login }
    pullRequest(number:$number) {
      headRefOid baseRefOid baseRefName closed merged mergedAt reviewDecision author { login }
      potentialMergeCommit { oid parents(first:2) { totalCount nodes { oid } } }
      mergeCommit { oid tree { oid } parents(first:2) { totalCount nodes { oid } } }
      reviews(last:100) {
        pageInfo { hasPreviousPage }
        nodes { state body lastEditedAt submittedAt commit { oid tree { oid } } author { __typename login } }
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

impl Membership {
    fn is_active_owner(&self) -> bool {
        self.role == MembershipRole::Admin && self.state == MembershipState::Active
    }
}

fn is_owner(repo_owner: &Actor, reviewer: &str, membership: Option<&Membership>) -> bool {
    match repo_owner.kind {
        Some(ActorKind::User) => reviewer.eq_ignore_ascii_case(&repo_owner.login),
        Some(ActorKind::Organization) => membership.is_some_and(Membership::is_active_owner),
        _ => false,
    }
}

fn review_scope_choice<'a>(
    pr: &'a PullRequest,
    scanned: &str,
    governance: Governance,
) -> Option<ScopeChoice<'a>> {
    if (governance == Governance::Independent && pr.review_decision != Some(ReviewState::Approved))
        || pr.reviews.page_info.has_previous_page
    {
        return None;
    }
    review_scope(pr, scanned, governance)
}

#[derive(Default, Debug, PartialEq, Eq)]
struct Grants {
    windows: BTreeMap<String, BTreeSet<String>>,
    external_users: BTreeMap<String, BTreeSet<String>>,
}

enum Entry<'a> {
    Window(&'a str),
    ExternalUser(&'a str),
}

struct EligibleReview<'a> {
    actor: String,
    digests: Vec<Entry<'a>>,
}

impl EligibleReview<'_> {
    fn grant(self, entries: &mut Grants) {
        for entry in self.digests {
            let (domain, digest) = match entry {
                Entry::Window(digest) => (&mut entries.windows, digest),
                Entry::ExternalUser(digest) => (&mut entries.external_users, digest),
            };
            domain
                .entry(digest.to_owned())
                .or_default()
                .insert(self.actor.clone());
        }
    }
}

fn eligible_reviews<'a>(
    pr: &'a PullRequest,
    scope: &ReviewScope<'_>,
    governance: Governance,
) -> Vec<EligibleReview<'a>> {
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
    let mut eligible = Vec::new();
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
            .filter_map(|line| {
                let (kind, value) = line.split_once(": ")?;
                if !digest(value, 64) {
                    return None;
                }
                match kind {
                    "ArchKeel-Window" => Some(Entry::Window(value)),
                    "ArchKeel-External-User"
                        if governance == Governance::Independent && name(&pr.author.login) =>
                    {
                        Some(Entry::ExternalUser(value))
                    }
                    _ => None,
                }
            })
            .collect();
        if !digests.is_empty() {
            eligible.push(EligibleReview { actor, digests });
        }
    }
    eligible
}

enum ReviewApi {
    Live,
    #[cfg(test)]
    Fixture(BTreeMap<String, serde_json::Value>),
}

impl ReviewApi {
    fn discover(&self, repo: &str, scanned: &str) -> Option<(u32, Integration)> {
        let associated = |sha: &str| {
            self.get::<Vec<lineage::AssociatedPullRequest>>(&format!(
                "repos/{repo}/commits/{sha}/pulls?per_page={ASSOCIATED_PR_PAGE_SIZE}"
            ))
        };
        let direct = associated(scanned)?;
        let (candidates, integration) = if direct.is_empty() {
            // GitHub associates a temporary merge ref with the PR through its head.
            let commit: lineage::PreviewCommit =
                self.get(&format!("repos/{repo}/git/commits/{scanned}"))?;
            (associated(commit.head(scanned)?)?, Integration::Preview)
        } else {
            (direct, Integration::Merged)
        };
        let number = unique_integrating_pr(candidates, repo, scanned, integration)?;
        Some((number, integration))
    }

    fn get<T: serde::de::DeserializeOwned>(&self, endpoint: &str) -> Option<T> {
        match self {
            Self::Live => gh(&[endpoint]),
            #[cfg(test)]
            Self::Fixture(replies) => serde_json::from_value(replies.get(endpoint)?.clone()).ok(),
        }
    }
}

fn authorized_reviewer(
    api: &ReviewApi,
    governance: Governance,
    repo_owner: &Actor,
    repo: &str,
    owner: &str,
    reviewer: &str,
) -> bool {
    match governance {
        Governance::Owner => {
            let membership = if repo_owner.kind == Some(ActorKind::Organization) {
                api.get(&format!("orgs/{owner}/memberships/{reviewer}"))
            } else {
                None
            };
            is_owner(repo_owner, reviewer, membership.as_ref())
        }
        Governance::Independent => api
            .get::<Permission>(&format!("repos/{repo}/collaborators/{reviewer}/permission"))
            .is_some_and(|p| {
                matches!(
                    p.permission,
                    RepositoryPermission::Admin
                        | RepositoryPermission::Maintain
                        | RepositoryPermission::Write
                )
            }),
    }
}

fn branch_requires_approval(api: &ReviewApi, repo: &str, base: &str) -> Option<()> {
    let base = base
        .bytes()
        .map(|b| format!("%{b:02X}"))
        .collect::<String>();
    let rules: Vec<BranchRule> = api.get(&format!("repos/{repo}/rules/branches/{base}"))?;
    rules
        .iter()
        .any(|rule| {
            rule.kind == RuleKind::PullRequest
                && rule
                    .parameters
                    .as_ref()
                    .and_then(|p| p.required_approving_review_count)
                    .unwrap_or(0)
                    > 0
        })
        .then_some(())
}

fn github_repo(remote: &str) -> Option<(&str, &str)> {
    let path = remote
        .strip_prefix("https://github.com/")
        .or_else(|| remote.strip_prefix("git@github.com:"))?;
    let (owner, project) = path.strip_suffix(".git").unwrap_or(path).split_once('/')?;
    (name(owner) && name(project)).then_some((owner, project))
}

pub(crate) fn fetch(scan: &Scanned, joined: bool) -> Option<WindowReviews> {
    let governance = match std::env::var("ARCHKEEL_GITHUB_GOVERNANCE").as_deref() {
        Err(std::env::VarError::NotPresent) | Ok("independent") => Governance::Independent,
        Ok("owner") => Governance::Owner,
        _ => return None,
    };
    let source = &scan.reply.facts().source;
    if (joined && governance != Governance::Independent)
        || source.dirty != Dirty::Known(false)
        || source.git_head != scan.request.source.git_head
        || scan.request.source.dirty != Dirty::Known(false)
        || !scan.reply.linked()
        || !digest(&source.git_head, 40)
    {
        return None;
    }
    let remote = scan.git_origin()?;
    let (owner, project) = github_repo(&remote)?;
    let repo = format!("{owner}/{project}");
    let choice = select_pull_request(std::env::var("ARCHKEEL_GITHUB_PR"), governance)?;
    let (number, discovered) = match choice {
        PullRequestChoice::Explicit(number) => (number, None),
        PullRequestChoice::DiscoverIntegration => {
            let (number, integration) = ReviewApi::Live.discover(&repo, &source.git_head)?;
            (number, Some(integration))
        }
    };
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
    if !repo_owner.login.eq_ignore_ascii_case(owner)
        || (discovered == Some(Integration::Preview) && !pr.is_current_preview(&source.git_head))
        || (discovered == Some(Integration::Merged)
            && (!pr.merged
                || pr
                    .merge_commit
                    .as_ref()
                    .is_none_or(|merge| merge.oid != source.git_head)))
    {
        return None;
    }
    let grants = fetch_grants(
        &pr,
        &source.git_head,
        governance,
        &repo_owner,
        owner,
        &repo,
        &ReviewApi::Live,
    )?;
    Some(WindowReviews::new(
        source.git_head.clone(),
        grants.windows,
        grants.external_users,
    ))
}

fn fetch_grants(
    pr: &PullRequest,
    scanned: &str,
    governance: Governance,
    repo_owner: &Actor,
    owner: &str,
    repo: &str,
    api: &ReviewApi,
) -> Option<Grants> {
    if governance == Governance::Independent {
        branch_requires_approval(api, repo, &pr.base_ref_name)?;
    }
    let mut entries = Grants::default();
    let Some(choice) = review_scope_choice(pr, scanned, governance) else {
        return Some(entries);
    };
    let comparison = match &choice {
        ScopeChoice::Known(_) => None,
        ScopeChoice::Compare { integrated, .. } => api.get(&format!(
            "repos/{repo}/compare/{integrated}...{scanned}?per_page=1"
        )),
    };
    let Some(scope) = choice.resolve(comparison.as_ref()) else {
        return Some(entries);
    };
    for review in eligible_reviews(pr, &scope, governance) {
        if authorized_reviewer(api, governance, repo_owner, repo, owner, &review.actor) {
            review.grant(&mut entries);
        }
    }
    Some(entries)
}

#[cfg(test)]
#[path = "../tests/unit/github_window_reviews_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit/github_window_reviews_lineage_tests.rs"]
mod lineage_tests;
