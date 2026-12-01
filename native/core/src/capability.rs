// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The capability check of the contract load: the one place that refuses a rule that the
//! configured collector cannot check in principle (AD-2260 rule 14). Missing evidence is no
//! refusal: a rule whose evidence is missing is UNKNOWN. Each branch names its profile
//! capability; a new profile limit is one more branch here, never a second refusal path.

use archkeel_contract::{head_of, kind_of, Rule};
use archkeel_facts::door::Unavailability;
use archkeel_store::Ingested;

use crate::contract::Usable;

/// The reason to refuse the contract for this reply, or `None` when the collector can check it.
pub(crate) fn refusal(reply: &Ingested, contract: &Usable) -> Option<String> {
    let facts = &reply.reply().facts;
    // Dart is supported at import level in 5.0: its collector states no symbol facts.
    if !facts.profile.public_symbols() {
        let symbols = contract.dart_symbol_rules();
        if !symbols.is_empty() {
            return Some(format!(
                "Dart is supported at import level in 5.0; rules that need Dart symbol facts are refused: {}",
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
