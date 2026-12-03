// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The capability check of the contract load: the one place that refuses a rule that the
//! configured collector cannot check in principle (AD-2260 rule 14). Missing evidence is no
//! refusal: a rule whose evidence is missing is UNKNOWN. Each branch names its profile
//! capability; a new profile limit is one more branch here, never a second refusal path.

use archkeel_contract::{head_of, kind_of, EntityKind, RelationshipKind, Rule, RuleKind};
use archkeel_facts::language::Language;
#[cfg(any(test, feature = "harness"))]
use archkeel_store::Ingested;
use serde::Serialize;

use crate::contract::Usable;

#[cfg(test)]
thread_local! {
    pub(crate) static CAPABILITY_DECISIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) struct Capability;

/// The admission condition for a rule kind in a profile.
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RuleSupport {
    Decided,
    Refused,
    WithoutTargetSymbol,
    CompilerFactsRequired,
}

impl RuleSupport {
    pub(crate) const ALL: [Self; 4] = [
        Self::Decided,
        Self::Refused,
        Self::WithoutTargetSymbol,
        Self::CompilerFactsRequired,
    ];
}

/// A profile limit on a declaration outside a rule.
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ContractLimit {
    SymbolPortsRefused,
    SymbolUmlRefused,
    UmlImportsRequireCompilerFacts,
}

impl Capability {
    /// State what the profile needs to accept this kind.
    pub(crate) fn rule_support(profile: Language, kind: RuleKind) -> RuleSupport {
        use Language::{Dart, Rust, TypeScript};
        use RuleKind as Kind;
        match (profile, kind) {
            (Rust | Dart | TypeScript, Kind::ForbiddenConstruct)
            | (Dart | TypeScript, Kind::UnusedPublic) => RuleSupport::Refused,
            (Dart | TypeScript, Kind::ForbiddenDependency) => RuleSupport::WithoutTargetSymbol,
            (
                Rust,
                Kind::CompleteRequires
                | Kind::InterfaceBoundary
                | Kind::ForbiddenDependency
                | Kind::SiblingIsolation
                | Kind::NoComponentCycles
                | Kind::ExternalDependencyScope
                | Kind::CompleteExternalScope,
            ) => RuleSupport::CompilerFactsRequired,
            _ => RuleSupport::Decided,
        }
    }

    pub(crate) fn contract_limits(profile: Language) -> &'static [ContractLimit] {
        use ContractLimit::{SymbolPortsRefused, SymbolUmlRefused, UmlImportsRequireCompilerFacts};
        match profile {
            Language::Python => &[],
            Language::Dart | Language::TypeScript => &[SymbolPortsRefused, SymbolUmlRefused],
            Language::Rust => &[SymbolUmlRefused, UmlImportsRequireCompilerFacts],
        }
    }

    /// Check the language of a supplied harness reply; the harness has no scan configuration.
    #[cfg(any(test, feature = "harness"))]
    pub(crate) fn harness_refusal(reply: Option<&Ingested>, contract: &Usable) -> Option<String> {
        Self::refusal_for(
            archkeel_collect::Prepared::language_of(reply?),
            false,
            contract,
        )
    }

    pub(crate) fn refusal_for(
        profile: Language,
        not_configured: bool,
        contract: &Usable,
    ) -> Option<String> {
        #[cfg(test)]
        CAPABILITY_DECISIONS.with(|count| count.set(count.get() + 1));
        let limits = Self::contract_limits(profile);
        if profile == Language::Rust {
            let unsupported: Vec<_> = std::iter::once(&contract.root)
                .chain(
                    contract
                        .tree
                        .iter()
                        .flat_map(|tree| tree.mounts().iter().map(|mount| mount.contract())),
                )
                .flat_map(|contract| contract.rules())
                .filter(|rule| Self::rule_support(profile, kind_of(rule)) == RuleSupport::Refused)
                .map(|rule| format!("{} ({:?})", head_of(rule).id().as_text(), kind_of(rule)))
                .collect();
            if !unsupported.is_empty() {
                return Some(format!(
                    "{} does not support these rule kinds: {}",
                    profile.display_name(),
                    unsupported.join(", ")
                ));
            }
        }
        let symbol_uml =
            limits.contains(&ContractLimit::SymbolUmlRefused) && uml_has_symbols(contract);
        if limits.contains(&ContractLimit::SymbolPortsRefused) {
            let mut symbols = symbol_rules(profile, contract);
            if symbol_uml {
                symbols.push("symbol-level UML target".to_owned());
            }
            if !symbols.is_empty() {
                let language = profile.display_name();
                return Some(format!(
                "{language} is supported at import level in 5.0; contract items that need {language} symbol facts are refused: {}",
                symbols.join(", ")
            ));
            }
        } else if symbol_uml {
            return Some("Rust does not support symbol-level UML targets".to_owned());
        }
        // A Rust door rule reads written sites, and only the compiler gives them (rule 5). Facts that
        // were not configured cannot check it; facts that failed leave the rule UNKNOWN instead.
        if profile == Language::Rust && not_configured {
            let mut doors = door_rules(profile, contract);
            if limits.contains(&ContractLimit::UmlImportsRequireCompilerFacts)
                && uml_has_imports(contract)
            {
                doors.push("UML import relationships".to_owned());
            }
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
}

/// The rules that need symbol facts. Dart and TypeScript are supported at import level only in 5.0.
fn symbol_rules(profile: Language, contract: &Usable) -> Vec<String> {
    let contracts = || {
        std::iter::once(&contract.root).chain(
            contract
                .tree
                .iter()
                .flat_map(|tree| tree.mounts().iter().map(|mount| mount.contract())),
        )
    };
    let mut found: Vec<String> = contracts()
        .flat_map(|contract| contract.rules())
        .filter(
            |rule| match Capability::rule_support(profile, kind_of(rule)) {
                RuleSupport::Refused => true,
                RuleSupport::WithoutTargetSymbol => {
                    matches!(rule, Rule::ForbiddenDependency(r) if r.target_symbol().is_some())
                }
                RuleSupport::Decided | RuleSupport::CompilerFactsRequired => false,
            },
        )
        .map(|rule| format!("{} ({:?})", head_of(rule).id().as_text(), kind_of(rule)))
        .collect();
    for contract in contracts() {
        if contract.components().iter().any(|component| {
            component
                .requires()
                .iter()
                .flatten()
                .flat_map(|required| required.through())
                .any(|port| port.as_text().contains(':'))
        }) {
            found.push("symbol-level through port".to_owned());
        }
    }
    for contract in contracts() {
        let entries = contract.components().iter().flat_map(|component| {
            component
                .public()
                .iter()
                .flatten()
                .filter(|entry| entry.as_text().contains(':'))
                .map(|entry| {
                    format!(
                        "component {} public entry {}",
                        component.id().as_text(),
                        entry.as_text()
                    )
                })
        });
        let entries: Vec<_> = entries.collect();
        if !entries.is_empty() {
            found.extend(entries);
            found.extend(
                contract
                    .rules()
                    .iter()
                    .filter(|rule| matches!(rule, Rule::InterfaceBoundary(_)))
                    .map(|rule| format!("{} ({:?})", head_of(rule).id().as_text(), kind_of(rule))),
            );
        }
    }
    found
}

fn uml_has_imports(contract: &Usable) -> bool {
    let Some(archkeel_model::UmlTarget::Compare(target)) = &contract.uml else {
        return false;
    };
    target.parts.iter().any(|part| {
        part.target
            .relationships()
            .iter()
            .any(|edge| *edge.kind() == RelationshipKind::Imports)
            || part.target.scopes().iter().any(|scope| {
                scope
                    .relationship_kinds()
                    .contains(&RelationshipKind::Imports)
            })
    })
}

fn uml_has_symbols(contract: &Usable) -> bool {
    let Some(archkeel_model::UmlTarget::Compare(target)) = &contract.uml else {
        return false;
    };
    let symbol = |kind: &EntityKind| {
        !matches!(
            kind,
            EntityKind::Component | EntityKind::Package | EntityKind::Module
        )
    };
    let symbol_relationship = |kind: &RelationshipKind| {
        !matches!(
            kind,
            RelationshipKind::Imports | RelationshipKind::Requires | RelationshipKind::Publishes
        )
    };
    target.parts.iter().any(|part| {
        part.target
            .entities()
            .iter()
            .any(|item| symbol(item.kind()))
            || part.target.relationships().iter().any(|edge| {
                symbol_relationship(edge.kind())
                    || edge
                        .through()
                        .iter()
                        .any(|port| port.as_text().contains(':'))
            })
            || part.target.scopes().iter().any(|scope| {
                scope.entity_kinds().iter().any(symbol)
                    || scope.relationship_kinds().iter().any(symbol_relationship)
            })
    })
}

/// The rules of the tree that read the compiler door inventory.
fn door_rules(profile: Language, contract: &Usable) -> Vec<String> {
    std::iter::once(&contract.root)
        .chain(
            contract
                .tree
                .iter()
                .flat_map(|tree| tree.mounts().iter().map(|mount| mount.contract())),
        )
        .flat_map(|contract| contract.rules())
        .filter(|rule| {
            Capability::rule_support(profile, kind_of(rule)) == RuleSupport::CompilerFactsRequired
        })
        .map(|rule| format!("{} ({:?})", head_of(rule).id().as_text(), kind_of(rule)))
        .collect()
}
