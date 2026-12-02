// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The capability check of the contract load: the one place that refuses a rule that the
//! configured collector cannot check in principle (AD-2260 rule 14). Missing evidence is no
//! refusal: a rule whose evidence is missing is UNKNOWN. Each branch names its profile
//! capability; a new profile limit is one more branch here, never a second refusal path.

use archkeel_contract::{head_of, kind_of, EntityKind, RelationshipKind, Rule, RuleKind};
use archkeel_facts::door::Unavailability;
use archkeel_facts::language::Language;
use archkeel_store::Ingested;

use crate::contract::Usable;

pub(crate) struct Capability;

impl Capability {
    /// Whether this profile can load a rule of this kind without symbol selectors.
    pub(crate) fn supports_kind(profile: Language, kind: RuleKind) -> bool {
        !Self::globally_refused(kind)
            && !(matches!(profile, Language::Python | Language::Rust)
                && matches!(
                    kind,
                    RuleKind::BoundaryTypes
                        | RuleKind::CallOwner
                        | RuleKind::ForbiddenCallArgument
                        | RuleKind::SymbolPlacement
                        | RuleKind::ProtocolDeclarations
                ))
            && !(profile == Language::Rust && kind == RuleKind::ForbiddenConstruct)
            && (!matches!(profile, Language::Dart | Language::TypeScript)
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

    pub(crate) fn globally_refused(kind: RuleKind) -> bool {
        matches!(
            kind,
            RuleKind::AllowedDependency
                | RuleKind::BoundedNumericOperand
                | RuleKind::CatalogArgument
                | RuleKind::CatalogUse
                | RuleKind::SourceOwnership
                | RuleKind::ForbiddenEffectUnderCondition
        )
    }

    /// The reason to refuse the contract for this reply, or `None` when the collector can check it.
    pub(crate) fn refusal(reply: Option<&Ingested>, contract: &Usable) -> Option<String> {
        let facts = reply.map(|reply| &reply.reply().facts);
        let not_configured = facts
            .and_then(|facts| facts.written_sites.as_ref())
            .is_some_and(|sites| sites.unavailable == Some(Unavailability::NotConfigured));
        Self::refusal_for(
            reply.map(archkeel_collect::Prepared::language_of),
            not_configured,
            contract,
        )
    }

    pub(crate) fn refusal_for(
        profile: Option<Language>,
        not_configured: bool,
        contract: &Usable,
    ) -> Option<String> {
        let unported: Vec<_> = std::iter::once(&contract.root)
            .chain(
                contract
                    .tree
                    .iter()
                    .flat_map(|tree| tree.mounts().iter().map(|mount| mount.contract())),
            )
            .flat_map(|contract| contract.rules())
            .filter(|rule| Self::globally_refused(kind_of(rule)))
            .map(|rule| format!("{} ({:?})", head_of(rule).id().as_text(), kind_of(rule)))
            .collect();
        if !unported.is_empty() {
            return Some(format!(
                "These rule kinds are not supported and are refused: {}",
                unported.join(", ")
            ));
        }
        let profile = profile?;
        if matches!(profile, Language::Python | Language::Rust) {
            let unsupported: Vec<_> = std::iter::once(&contract.root)
                .chain(
                    contract
                        .tree
                        .iter()
                        .flat_map(|tree| tree.mounts().iter().map(|mount| mount.contract())),
                )
                .flat_map(|contract| contract.rules())
                .filter(|rule| !Self::supports_kind(profile, kind_of(rule)))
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
        if matches!(profile, Language::Dart | Language::TypeScript) {
            let mut symbols = symbol_rules(contract);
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
            if uml_has_symbols(contract) {
                symbols.push("symbol-level UML target".to_owned());
            }
            if !symbols.is_empty() {
                let language = profile.display_name();
                return Some(format!(
                "{language} is supported at import level in 5.0; contract items that need {language} symbol facts are refused: {}",
                symbols.join(", ")
            ));
            }
        }
        if profile == Language::Rust && uml_has_symbols(contract) {
            return Some("Rust does not support symbol-level UML targets".to_owned());
        }
        // A Rust door rule reads written sites, and only the compiler gives them (rule 5). Facts that
        // were not configured cannot check it; facts that failed leave the rule UNKNOWN instead.
        if profile == Language::Rust && not_configured {
            let mut doors = door_rules(contract);
            if uml_has_imports(contract) {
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
fn symbol_rules(contract: &Usable) -> Vec<String> {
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
        .filter(|rule| {
            !Capability::supports_kind(Language::TypeScript, kind_of(rule))
                || matches!(rule, Rule::ForbiddenDependency(r) if r.target_symbol().is_some())
        })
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
fn door_rules(contract: &Usable) -> Vec<String> {
    std::iter::once(&contract.root)
        .chain(
            contract
                .tree
                .iter()
                .flat_map(|tree| tree.mounts().iter().map(|mount| mount.contract())),
        )
        .flat_map(|contract| contract.rules())
        .filter(|rule| {
            matches!(
                rule,
                Rule::CompleteRequires(_)
                    | Rule::InterfaceBoundary(_)
                    | Rule::ForbiddenDependency(_)
                    | Rule::SiblingIsolation(_)
                    | Rule::NoComponentCycles(_)
                    | Rule::ExternalDependencyScope(_)
                    | Rule::CompleteExternalScope(_)
            )
        })
        .map(|rule| format!("{} ({:?})", head_of(rule).id().as_text(), kind_of(rule)))
        .collect()
}
