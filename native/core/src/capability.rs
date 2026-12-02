// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The capability check of the contract load: the one place that refuses a rule that the
//! configured collector cannot check in principle (AD-2260 rule 14). Missing evidence is no
//! refusal: a rule whose evidence is missing is UNKNOWN. Each branch names its profile
//! capability; a new profile limit is one more branch here, never a second refusal path.

use archkeel_contract::{head_of, kind_of, Rule, RuleKind};
use archkeel_facts::door::Unavailability;
use archkeel_facts::envelope::Profile;
use archkeel_store::Ingested;
use serde::Serialize;

use crate::contract::Usable;

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Status {
    Decided,
    Refused,
}

impl Status {
    pub(crate) const ALL: [Self; 2] = [Self::Decided, Self::Refused];
}

pub(crate) fn status(profile: Profile, kind: RuleKind) -> Status {
    if supports_kind(profile, kind) {
        Status::Decided
    } else {
        Status::Refused
    }
}

/// Whether this profile can load a rule of this kind without symbol selectors.
pub(crate) fn supports_kind(profile: Profile, kind: RuleKind) -> bool {
    !archkeel_model::undecided_kind(kind)
        && (!profile.import_level_only()
            || !matches!(
                kind,
                RuleKind::CallOwner
                    | RuleKind::ForbiddenCallArgument
                    | RuleKind::CatalogArgument
                    | RuleKind::CatalogUse
                    | RuleKind::ForbiddenEffectUnderCondition
                    | RuleKind::ForbiddenConstruct
                    | RuleKind::SourceOwnership
                    | RuleKind::SymbolPlacement
                    | RuleKind::BoundaryTypes
                    | RuleKind::BoundedNumericOperand
                    | RuleKind::ProtocolDeclarations
                    | RuleKind::UnusedPublic
            ))
}

/// The reason to refuse the contract for this reply, or `None` when the collector can check it.
pub(crate) fn refusal(reply: Option<&Ingested>, contract: &Usable) -> Option<String> {
    let unported: Vec<_> = std::iter::once(&contract.root)
        .chain(
            contract
                .tree
                .iter()
                .flat_map(|tree| tree.mounts().iter().map(|mount| mount.contract())),
        )
        .flat_map(|contract| contract.rules())
        .filter(|rule| !supports_kind(Profile::Python, kind_of(rule)))
        .map(|rule| format!("{} ({:?})", head_of(rule).id().as_text(), kind_of(rule)))
        .collect();
    if !unported.is_empty() {
        return Some(format!(
            "These rule kinds are not implemented and are refused: {}",
            unported.join(", ")
        ));
    }
    let facts = &reply?.reply().facts;
    if facts.profile.import_level_only() {
        let mut symbols = contract.symbol_rules();
        for item in std::iter::once(&contract.root).chain(
            contract
                .tree
                .iter()
                .flat_map(|tree| tree.mounts().iter().map(|mount| mount.contract())),
        ) {
            let before = symbols.len();
            for component in item.components() {
                for entry in component.public().iter().flatten() {
                    if entry.as_text().contains(':') {
                        symbols.push(format!(
                            "component {} public entry {}",
                            component.id().as_text(),
                            entry.as_text()
                        ));
                    }
                }
            }
            if symbols.len() != before {
                symbols.extend(
                    item.rules()
                        .iter()
                        .filter(|rule| matches!(rule, Rule::InterfaceBoundary(_)))
                        .map(|rule| {
                            format!("{} ({:?})", head_of(rule).id().as_text(), kind_of(rule))
                        }),
                );
            }
        }
        if !symbols.is_empty() {
            let language = facts.profile.display_name();
            return Some(format!(
                "{language} is supported at import level in 5.0; contract items that need {language} symbol facts are refused: {}",
                symbols.join(", ")
            ));
        }
    }
    // A Rust door rule reads written sites, and only the compiler gives them (rule 5). Facts that
    // were not configured cannot check it; facts that failed leave the rule UNKNOWN instead.
    let not_configured = facts
        .written_sites
        .as_ref()
        .is_some_and(|sites| sites.unavailable == Some(Unavailability::NotConfigured));
    if not_configured {
        let doors = door_rules(contract);
        if !doors.is_empty() {
            return Some(format!(
                "Rust door rules need compiler facts, and this run has none: builds are not allowed \
                 or the contract does not declare the premise rust_type_reach. Allow builds \
                 (ARCHKEEL_ALLOW_BUILD=1) and declare the premise, or remove these rules: {}",
                doors.join(", ")
            ));
        }
    }
    None
}

/// The rules of the tree that read written Rust sites: `complete_requires` and
/// `interface_boundary`.
fn door_rules(contract: &Usable) -> Vec<String> {
    std::iter::once(&contract.root)
        .chain(
            contract
                .tree
                .iter()
                .flat_map(|tree| tree.mounts().iter().map(|mount| mount.contract())),
        )
        .flat_map(|contract| contract.rules())
        .filter(|rule| matches!(rule, Rule::CompleteRequires(_) | Rule::InterfaceBoundary(_)))
        .map(|rule| format!("{} ({:?})", head_of(rule).id().as_text(), kind_of(rule)))
        .collect()
}
