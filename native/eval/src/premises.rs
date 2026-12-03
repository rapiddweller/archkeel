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
    Settings, TrojanHorse, TrojanHorseProblem, TrojanHorses, UsedPremise,
};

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
            return vec![&cited.import];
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
            Ok(sites) => {
                for site in sites {
                    by_gap.entry(site.gap).or_default().push(index);
                    matches.push((index, declaration, site));
                }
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
) -> Result<Vec<&'a TrojanHorse<'f>>, TrojanHorseProblem> {
    if declaration.scope().is_some() && declaration.statement().is_none() {
        return Err(TrojanHorseProblem::ScopeWithoutStatement);
    }
    let word = declaration.trojan_horse();
    let form = if word.is_empty() {
        None
    } else {
        Some(TrojanHorseForm::of_word(word).ok_or(TrojanHorseProblem::Form)?)
    };
    let expected = declaration
        .site_count()
        .map_or(1, |count| usize::try_from(count).unwrap_or(0));
    let sites = reach_sites(&evidence.sites, declaration, form, expected);
    if sites.is_empty() || sites.len() < expected {
        Err(TrojanHorseProblem::Unmatched(nearby_reach_sites(
            &evidence.sites,
            declaration,
            form,
        )))
    } else if sites.len() > expected {
        Err(TrojanHorseProblem::Ambiguous(sites.len()))
    } else {
        Ok(sites)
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

fn declared(model: &Model, rule: &Rule) -> Option<UsedPremise> {
    if crate::gap_effects::reads_page_loads(model, rule) {
        if let Some(premise) = page_load(model) {
            return Some(premise);
        }
    }
    let reads_pairs = matches!(
        rule,
        Rule::ForbiddenDependency(_)
            | Rule::SiblingIsolation(_)
            | Rule::LayerOrder(_)
            | Rule::CompleteRequires(_)
            | Rule::NoComponentCycles(_)
            | Rule::InterfaceBoundary(_)
    );
    if reads_pairs
        && model.has_written_coverage()
        && declared_premise_id(model.contract(), PremiseName::RustTypeReach).is_some()
    {
        return Some(UsedPremise {
            kind: PremiseKind::Declared(PremiseName::RustTypeReach),
            subject: "written Rust inventory".to_owned(),
        });
    }
    None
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
