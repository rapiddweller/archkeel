// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decide which contract premises support an evaluated check.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::{declared_premise_id, Contract, PremiseName, Rule, TrojanHorseReach};
use archkeel_facts::data::TrojanHorseForm;
use archkeel_facts::envelope::Facts;
use archkeel_facts::vocab::SiteNamespace;
use archkeel_model::{
    in_scope, nearby_reach_sites, reach_sites, Applied, Model, PremiseKind, ReachEvidence,
    ReachQuery, Settings, TrojanHorse, TrojanHorseProblem, TrojanHorses, UsedPremise,
};

use serde::Serialize;

use crate::violation::{EvidenceOrigin, Violation};

/// Collect the union of suppliers for the cited FAIL proof before Report truncates its paths.
pub(crate) fn declared_reach(violations: &[Violation], applied: &[Applied]) -> Vec<String> {
    if violations.is_empty() || applied.is_empty() {
        return Vec::new();
    }
    let suppliers: BTreeMap<_, _> = applied
        .iter()
        .flat_map(|site| {
            site.edges
                .iter()
                .map(|(_, import)| (import.as_str(), site.id.as_str()))
        })
        .collect();
    let mut ids = BTreeSet::new();
    for violation in violations {
        let imports = declared_imports(violation);
        if imports.is_empty() {
            return Vec::new();
        }
        for import in imports {
            let Some(&supplier) = suppliers.get(import.as_str()) else {
                return Vec::new();
            };
            ids.insert(supplier);
        }
    }
    ids.into_iter().map(str::to_owned).collect()
}

fn declared_imports(violation: &Violation) -> Vec<&String> {
    let path = match violation {
        Violation::Cycle(cycle) if cycle.evidence_origin() == EvidenceOrigin::Declared => {
            &cycle.path
        }
        Violation::Forbidden { chain, .. } if !chain.is_empty() => chain,
        Violation::Forbidden { cited, .. }
        | Violation::OutsideScope { cited, .. }
        | Violation::Undeclared { cited, .. }
        | Violation::Peer { cited, .. }
        | Violation::Unrequired { cited, .. }
        | Violation::PrivateImport { cited, .. }
            if cited.possible && !cited.evidence.is_empty() =>
        {
            return cited.import.iter().collect();
        }
        _ => return Vec::new(),
    };
    path.iter()
        .filter(|step| step.possible)
        .flat_map(|step| &step.imports)
        .collect()
}

/// Decide which declared reaches apply to this collected scope.
pub fn decide_reach(contract: &Contract, facts: &Facts, settings: &Settings) -> TrojanHorses {
    let Some(declarations) = contract.declarations().as_ref() else {
        return TrojanHorses::default();
    };
    let entries = declarations.trojan_horse_reach();
    if entries.is_empty() {
        return TrojanHorses::default();
    }

    let evidence = ReachEvidence::of(facts);
    let mut by_gap: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    let mut matches = Vec::new();
    let mut problems = Vec::new();
    for (index, declaration) in entries.iter().enumerate() {
        match selected_reach(declaration, &evidence) {
            Ok(site) => {
                by_gap.entry(site.gap).or_default().push(index);
                matches.push((index, declaration, site));
            }
            Err(problem) => problems.push((index, declaration.id().as_text().to_owned(), problem)),
        }
    }

    let mut applied = Vec::new();
    for (index, declaration, site) in matches {
        let shared = by_gap.get(site.gap).map_or(&[][..], Vec::as_slice);
        let assignment = if shared.len() == 1 {
            decide_bound(declaration, site, &evidence)
                .and_then(|covered| evidence.assign(declaration, site, settings, covered))
        } else {
            let conflicts = shared
                .iter()
                .copied()
                .filter(|other| *other != index)
                .filter_map(|other| entries.get(other))
                .map(|other| other.id().as_text().to_owned())
                .collect();
            Err(TrojanHorseProblem::Repeated(conflicts))
        };
        match assignment {
            Ok(assignment) => applied.push(assignment),
            Err(problem) => problems.push((index, declaration.id().as_text().to_owned(), problem)),
        }
    }
    TrojanHorses::from_decisions(applied, problems)
}

fn selected_reach<'a, 'f>(
    declaration: &TrojanHorseReach,
    evidence: &'a ReachEvidence<'f>,
) -> Result<&'a TrojanHorse<'f>, TrojanHorseProblem> {
    if declaration.site_count().is_some() {
        return Err(TrojanHorseProblem::LegacyCount);
    }
    if declaration.scope().is_some() && declaration.statement().is_none() {
        return Err(TrojanHorseProblem::ScopeWithoutStatement);
    }
    let word = declaration.trojan_horse();
    let form = if word.is_empty() {
        None
    } else {
        Some(TrojanHorseForm::of_word(word).ok_or(TrojanHorseProblem::Form)?)
    };
    let query = ReachQuery {
        horses: &evidence.sites,
        declaration,
        form,
    };
    match reach_sites(query).as_slice() {
        [] => Err(TrojanHorseProblem::Unmatched(nearby_reach_sites(query))),
        [site] => Ok(*site),
        sites => Err(TrojanHorseProblem::Ambiguous(sites.len())),
    }
}

fn decide_bound(
    declaration: &TrojanHorseReach,
    site: &TrojanHorse<'_>,
    evidence: &ReachEvidence<'_>,
) -> Result<Vec<String>, TrojanHorseProblem> {
    if let Some(&count) = evidence.unresolved.get(site.gap) {
        return Err(TrojanHorseProblem::Unresolved(count));
    }
    let (covered, blocking): (Vec<_>, Vec<_>) =
        evidence.importers(site).into_iter().partition(|module| {
            declaration
                .covers()
                .iter()
                .any(|prefix| in_scope(module, prefix.as_text()))
        });
    if !blocking.is_empty() {
        return Err(TrojanHorseProblem::Exported(blocking));
    }
    if *declaration.user_code() {
        if let Some(class @ (SiteNamespace::Shared | SiteNamespace::Default)) = site.namespace {
            return Err(TrojanHorseProblem::UserCodeNamespace(class));
        }
        if evidence.import_state.contains(site.module) {
            return Err(TrojanHorseProblem::UserCodeImportState);
        }
    }
    Ok(covered)
}

pub(crate) fn for_rule(
    model: &Model,
    rule: &Rule,
    users: Vec<&archkeel_model::PublicItem>,
) -> Vec<UsedPremise> {
    let reach = crate::gap_effects::assumed(model, rule)
        .into_iter()
        .filter_map(|reach| {
            if model.graph().windows().contains_key(&reach.gap) {
                return None;
            }
            Some(if reach.user_code {
                UsedPremise {
                    kind: PremiseKind::Declared(PremiseName::UserCodeOutsideProduct),
                    subject: reach.id.clone(),
                }
            } else {
                UsedPremise {
                    kind: PremiseKind::TrojanHorseReach,
                    subject: reach.site(),
                }
            })
        });
    let users = users.into_iter().map(|item| UsedPremise {
        kind: PremiseKind::ExternalUser,
        subject: format!("{}:{}", item.module, item.name),
    });
    reach.chain(users).chain(declared(model, rule)).collect()
}

fn declared(model: &Model, rule: &Rule) -> impl Iterator<Item = UsedPremise> {
    let page = crate::gap_effects::reads_profile_page_loads(model, rule)
        .then(|| page_load(model))
        .flatten();
    page.into_iter()
}

pub(crate) fn page_load(model: &Model) -> Option<UsedPremise> {
    let name = PremiseName::StaticPagesServedFromTheirDirectory;
    let id = model.static_serving_used()?;
    Some(UsedPremise {
        kind: PremiseKind::Declared(name),
        subject: id.to_owned(),
    })
}

/// Decide whether this contract supplies a static page mapping premise.
pub fn static_serving(contract: &Contract) -> Option<&str> {
    declared_premise_id(contract, PremiseName::StaticPagesServedFromTheirDirectory)
}

/// The approved contract decision that a finding or a passing row uses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
pub struct WindowDecision {
    /// The premise of the decision.
    pub premise_id: String,
    /// The role that made the decision.
    #[schemars(with = "String")]
    pub decided_by: archkeel_contract::DecidedBy,
    /// The role of the author.
    #[schemars(with = "String")]
    pub authored_by: archkeel_contract::DecidedBy,
    /// The person or agent role that approved the decision.
    pub approved_by: String,
    /// The ID of the contract approval.
    pub pattern_id: String,
}

/// A premise on which a passing rule rests.
#[derive(Clone)]
pub enum RulePremise {
    /// An independent review of one stated external user.
    ExternalUser {
        /// The exact public name.
        symbol: String,
        /// The reviewed entry.
        digest: String,
        /// The reviewed Git commit.
        revision: String,
        /// The authenticated reviewer.
        approved_by: String,
    },
    /// A window approved in the contract.
    Approved(WindowDecision),
    /// An exact lexical owner actually exempted by the architect for this construct.
    ExactSource(String),
}

/// Authenticated reviewer logins for each exact contract entry digest.
pub struct WindowReviews {
    /// The clean commit of the linked scan.
    revision: String,
    /// Window entries from the selected governance policy.
    pub(crate) windows: BTreeMap<String, BTreeSet<String>>,
    /// External users from independent approvals of this exact commit.
    external_users: BTreeMap<String, BTreeSet<String>>,
}

impl WindowReviews {
    /// Bind the two independent review domains to a linked scan.
    pub fn new(
        revision: String,
        windows: BTreeMap<String, BTreeSet<String>>,
        external_users: BTreeMap<String, BTreeSet<String>>,
    ) -> Self {
        Self {
            revision,
            windows,
            external_users,
        }
    }
}

/// Each rule and name needs one verified consumer. The record identifies the exact entry.
pub(crate) type ExternalUsers = BTreeMap<String, BTreeMap<String, RulePremise>>;

fn external_digest(
    revision: &str,
    rule: &str,
    symbol: &str,
    consumer: &str,
    rationale: &str,
) -> String {
    let mut bytes = String::from("ArchKeel-External-User/v1");
    for field in [revision, rule, symbol, consumer, rationale] {
        bytes.push_str(&format!("{}:{field}", field.len()));
    }
    archkeel_facts::identity::sha256_hex(bytes.as_bytes())
}

pub(crate) fn external_users(
    model: &Model,
    reviews: Option<&crate::WindowReviews>,
) -> ExternalUsers {
    let mut approved = ExternalUsers::new();
    let Some(reviews) = reviews.filter(|r| !r.external_users.is_empty()) else {
        return approved;
    };
    if model
        .graph()
        .evidence_all()
        .into_iter()
        .any(|g| !g.linked() || g.settings().producer() != archkeel_model::Producer::Trusted)
    {
        return approved;
    }
    for rule in model.contract().rules() {
        let Rule::UnusedPublic(spec) = rule else {
            continue;
        };
        let id = archkeel_contract::head_of(rule).id().as_text();
        for user in spec.external_users() {
            let symbol = user.symbol();
            let digest = external_digest(
                &reviews.revision,
                id,
                symbol,
                user.consumer(),
                user.rationale(),
            );
            let Some(actor) = reviews
                .external_users
                .get(&digest)
                .and_then(BTreeSet::first)
            else {
                continue;
            };
            approved
                .entry(id.to_owned())
                .or_default()
                .entry(symbol.clone())
                .or_insert_with(|| RulePremise::ExternalUser {
                    symbol: symbol.clone(),
                    digest,
                    revision: reviews.revision.clone(),
                    approved_by: actor.clone(),
                });
        }
    }
    approved
}

pub(crate) fn reviewed(
    id: &str,
    premises: Vec<UsedPremise>,
    approvals: &ExternalUsers,
) -> (Vec<UsedPremise>, Vec<RulePremise>) {
    let mut missing = Vec::new();
    let mut users = BTreeMap::new();
    for premise in premises {
        if let Some(approval) = approvals
            .get(id)
            .and_then(|rule| rule.get(&premise.subject))
            .filter(|_| premise.kind == PremiseKind::ExternalUser)
        {
            users.insert(premise.subject, approval.clone());
        } else {
            missing.push(premise);
        }
    }
    (missing, users.into_values().collect())
}

#[cfg(test)]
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
        let result = rows.rules()[0]
            .1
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
