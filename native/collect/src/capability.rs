// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The capability check of the contract load: the one place that refuses a rule that the
//! configured collector cannot check in principle (AD-2260 rule 14). Missing evidence is no
//! refusal: a rule whose evidence is missing is UNKNOWN. Each branch names its profile
//! capability; a new profile limit is one more branch here, never a second refusal path.

use archkeel_contract::{
    head_of, kind_of, Contract, EntityKind, RelationshipKind, Rule, RuleKind, Target,
};
use archkeel_facts::language::Language;
use serde::Serialize;

/// Capability registration of the linked producers.
pub struct Capability;

/// The admission condition for a rule kind in a profile.
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleSupport {
    /// The producer can collect the evidence the rule reads.
    Decided,
    /// The producer does not support this rule.
    Refused,
    /// The rule supports only a module target.
    WithoutTargetSymbol,
    /// The rule needs the compiler inventory.
    CompilerFactsRequired,
}

impl RuleSupport {
    /// The values used in the public rule catalogue.
    pub const ALL: [Self; 4] = [
        Self::Decided,
        Self::Refused,
        Self::WithoutTargetSymbol,
        Self::CompilerFactsRequired,
    ];
}

/// A profile limit on a declaration outside a rule.
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractLimit {
    /// Component ports can only name modules.
    SymbolPortsRefused,
    /// The producer does not read symbol-level UML evidence.
    SymbolUmlRefused,
    /// UML import relationships need the compiler inventory.
    UmlImportsRequireCompilerFacts,
}

impl Capability {
    /// State what the profile needs to accept this kind.
    pub fn rule_support(profile: Language, kind: RuleKind) -> RuleSupport {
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

    /// The declaration limits of the selected producer.
    pub fn contract_limits(profile: Language) -> &'static [ContractLimit] {
        use ContractLimit::{SymbolPortsRefused, SymbolUmlRefused, UmlImportsRequireCompilerFacts};
        match profile {
            Language::Python => &[],
            Language::Dart | Language::TypeScript => &[SymbolPortsRefused, SymbolUmlRefused],
            Language::Rust => &[SymbolUmlRefused, UmlImportsRequireCompilerFacts],
        }
    }

    /// Refuse unsupported intent or return the declarations that need compiler evidence.
    pub fn requirements(profile: Language, contracts: &[&Contract]) -> Result<Vec<String>, String> {
        let limits = Self::contract_limits(profile);
        let uml = || {
            contracts
                .iter()
                .filter_map(|contract| contract.declarations().as_ref()?.uml().as_ref())
        };
        let mut unsupported = Vec::new();
        let mut compiler = Vec::new();
        for rule in contracts.iter().flat_map(|contract| contract.rules()) {
            match Self::rule_support(profile, kind_of(rule)) {
                RuleSupport::Refused => unsupported.push(rule_label(rule)),
                RuleSupport::WithoutTargetSymbol if matches!(rule, Rule::ForbiddenDependency(r) if r.target_symbol().is_some()) =>
                {
                    unsupported.push(rule_label(rule));
                }
                RuleSupport::CompilerFactsRequired => compiler.push(rule_label(rule)),
                _ => {}
            }
        }
        let symbol_uml =
            limits.contains(&ContractLimit::SymbolUmlRefused) && uml_has_symbols(uml());
        if limits.contains(&ContractLimit::SymbolPortsRefused) {
            unsupported.extend(symbol_ports(contracts));
            if symbol_uml {
                unsupported.push("symbol-level UML target".to_owned());
            }
            if !unsupported.is_empty() {
                let language = profile.display_name();
                return Err(format!(
                    "{language} is supported at import level in 5.0; contract items that need {language} symbol facts are refused: {}",
                    unsupported.join(", ")
                ));
            }
        } else {
            if !unsupported.is_empty() {
                return Err(format!(
                    "{} does not support these rule kinds: {}",
                    profile.display_name(),
                    unsupported.join(", ")
                ));
            }
            if symbol_uml {
                return Err(format!(
                    "{} does not support symbol-level UML targets",
                    profile.display_name()
                ));
            }
        }
        if limits.contains(&ContractLimit::UmlImportsRequireCompilerFacts) && uml_has_imports(uml())
        {
            compiler.push("UML import relationships".to_owned());
        }
        Ok(compiler)
    }
}

fn rule_label(rule: &Rule) -> String {
    format!("{} ({:?})", head_of(rule).id().as_text(), kind_of(rule))
}

fn symbol_ports(contracts: &[&Contract]) -> Vec<String> {
    let mut found = Vec::new();
    for contract in contracts {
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
    for contract in contracts {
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

fn uml_has_imports<'a>(mut targets: impl Iterator<Item = &'a Target>) -> bool {
    targets.any(|target| {
        target
            .relationships()
            .iter()
            .any(|edge| *edge.kind() == RelationshipKind::Imports)
            || target.scopes().iter().any(|scope| {
                scope
                    .relationship_kinds()
                    .contains(&RelationshipKind::Imports)
            })
    })
}

fn uml_has_symbols<'a>(mut targets: impl Iterator<Item = &'a Target>) -> bool {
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
    targets.any(|target| {
        target.entities().iter().any(|item| symbol(item.kind()))
            || target.relationships().iter().any(|edge| {
                symbol_relationship(edge.kind())
                    || edge
                        .through()
                        .iter()
                        .any(|port| port.as_text().contains(':'))
            })
            || target.scopes().iter().any(|scope| {
                scope.entity_kinds().iter().any(symbol)
                    || scope.relationship_kinds().iter().any(symbol_relationship)
            })
    })
}
