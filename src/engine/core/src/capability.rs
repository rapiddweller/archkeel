// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The capability check of the contract load: the one place that refuses a rule that the
//! configured collector cannot check in principle (AD-2260 rule 14). A missing observation
//! in an admitted scan can still produce UNKNOWN.

use std::collections::BTreeMap;

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_contract::{
    declaration_forms, head_of, kind_of, rule_forms, Contract, DeclarationForm, EntityKind,
    RelationshipKind, Rule, RuleForm, RuleKind, Target, TargetKind,
};
use archkeel_eval::{rule_window_kinds, WindowKind};
use archkeel_facts::language::Language;
use archkeel_model::WindowDiagnosis;
use archkeel_runner::{evidence, Availability, Evidence};
use serde::Serialize;

/// Capability registration of the linked producers.
pub(crate) struct Capability;

/// The admission condition for a rule kind in a profile.
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RuleSupport {
    /// The producer can collect the evidence the rule reads.
    Decided,
    /// The producer does not support this rule.
    Refused,
    /// The rule supports only a module target.
    WithoutTargetSymbol,
    /// A written direct module import only.
    DirectModuleImportsOnly,
    /// The rule needs the compiler inventory.
    CompilerFactsRequired,
}

impl RuleSupport {
    /// The values used in the public rule catalogue.
    pub(crate) const ALL: [Self; 5] = [
        Self::Decided,
        Self::Refused,
        Self::WithoutTargetSymbol,
        Self::DirectModuleImportsOnly,
        Self::CompilerFactsRequired,
    ];
}

/// A profile limit on a declaration outside a rule.
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ContractLimit {
    /// Syntax evidence supports inventories and independent file limits only.
    SyntaxOnly,
    /// Component ports can only name modules.
    SymbolPortsRefused,
    /// The producer does not read symbol-level UML evidence.
    SymbolUmlRefused,
    /// The producer provides no complete relationship graph.
    UmlRefused,
    /// UML import relationships need the compiler inventory.
    UmlImportsRequireCompilerFacts,
}

impl Capability {
    /// State what the profile needs to accept this kind.
    pub(crate) fn rule_support(profile: Language, kind: RuleKind) -> RuleSupport {
        Self::support(
            kind,
            evidence(profile, Self::need(kind)),
            evidence(profile, Evidence::DependencyGraph),
            evidence(profile, Evidence::ImportSymbols),
        )
    }

    fn need(kind: RuleKind) -> Evidence {
        match kind {
            RuleKind::Limit => Evidence::Inventory,
            RuleKind::ForbiddenConstruct => Evidence::Constructs,
            RuleKind::RootLayout | RuleKind::CompleteAssignment | RuleKind::LayerOrder => {
                Evidence::ModuleLayout
            }
            RuleKind::ForbiddenDependency => Evidence::ModuleImports,
            RuleKind::SignatureConformity => Evidence::Signatures,
            RuleKind::UnusedPublic => Evidence::PublicUses,
            RuleKind::CompleteRequires
            | RuleKind::SiblingIsolation
            | RuleKind::NoComponentCycles
            | RuleKind::InterfaceBoundary
            | RuleKind::ExternalDependencyScope
            | RuleKind::CompleteExternalScope => Evidence::DependencyGraph,
        }
    }

    fn support(
        kind: RuleKind,
        required: Availability,
        graph: Availability,
        symbols: Availability,
    ) -> RuleSupport {
        if required == Availability::Unsupported {
            return RuleSupport::Refused;
        }
        if kind == RuleKind::ForbiddenDependency && graph == Availability::Unsupported {
            return RuleSupport::DirectModuleImportsOnly;
        }
        if required == Availability::WithCompiler {
            return RuleSupport::CompilerFactsRequired;
        }
        if kind == RuleKind::ForbiddenDependency && symbols == Availability::Unsupported {
            return RuleSupport::WithoutTargetSymbol;
        }
        RuleSupport::Decided
    }

    /// The declaration limits of the selected producer.
    pub(crate) fn contract_limits(profile: Language) -> Vec<ContractLimit> {
        let has = |item| evidence(profile, item) != Availability::Unsupported;
        if !has(Evidence::ModuleImports) {
            return vec![ContractLimit::SyntaxOnly];
        }
        let mut limits = Vec::new();
        if !has(Evidence::SymbolPorts) {
            limits.push(ContractLimit::SymbolPortsRefused);
        }
        if !has(Evidence::DependencyGraph) {
            limits.push(ContractLimit::UmlRefused);
        } else if !has(Evidence::SymbolUml) {
            limits.push(ContractLimit::SymbolUmlRefused);
        }
        if evidence(profile, Evidence::ModuleImports) == Availability::WithCompiler {
            limits.push(ContractLimit::UmlImportsRequireCompilerFacts);
        }
        limits
    }

    /// Refuse unsupported intent independently of the selected evidence.
    ///
    /// A rule over a source that lies outside `namespace` is no concern of this collector: a system of several
    /// profiles holds a rule for each of its parts, and the Python part's `forbidden_construct` must not refuse the
    /// TypeScript part. An empty namespace concerns every rule.
    pub(crate) fn validate_support(
        profile: Language,
        contracts: &[&Contract],
        namespace: &str,
    ) -> Result<(), String> {
        let limits = Self::contract_limits(profile);
        let uml = || {
            contracts
                .iter()
                .filter_map(|contract| contract.declarations().as_ref()?.uml().as_ref())
        };
        let mut unsupported = Vec::new();
        let defaults: Vec<_> = contracts
            .iter()
            .filter_map(|c| c.default_conformity())
            .collect();
        for rule in contracts
            .iter()
            .flat_map(|contract| contract.rules())
            .chain(&defaults)
            .filter(|rule| concerns(rule, namespace))
        {
            match Self::rule_support(profile, kind_of(rule)) {
                RuleSupport::Refused => unsupported.push(rule_label(rule)),
                RuleSupport::DirectModuleImportsOnly if matches!(rule, Rule::ForbiddenDependency(r) if r.target_symbol().is_some() || *r.indirect() || *r.target_kind() != TargetKind::Module) =>
                {
                    unsupported.push(format!("{} (direct module imports only)", rule_label(rule)));
                }
                RuleSupport::WithoutTargetSymbol if matches!(rule, Rule::ForbiddenDependency(r) if r.target_symbol().is_some()) =>
                {
                    unsupported.push(rule_label(rule));
                }
                _ => {}
            }
        }
        if (limits.contains(&ContractLimit::SyntaxOnly)
            || limits.contains(&ContractLimit::UmlRefused))
            && uml().next().is_some()
        {
            unsupported.push("UML comparison".to_owned());
        }
        if limits.contains(&ContractLimit::SymbolPortsRefused) {
            unsupported.extend(symbol_ports(contracts, namespace));
        }
        let symbol_uml =
            limits.contains(&ContractLimit::SymbolUmlRefused) && uml_has_symbols(uml());
        if limits.contains(&ContractLimit::SymbolPortsRefused)
            && !limits.contains(&ContractLimit::UmlRefused)
        {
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
        Ok(())
    }
}

/// True when the collector of `namespace` reads the source of the rule: a rule over another source is read by the
/// collector of that source.
fn concerns(rule: &Rule, namespace: &str) -> bool {
    use archkeel_model::in_scope;
    let source = match rule {
        Rule::ForbiddenConstruct(rule) => rule.source().as_text(),
        Rule::UnusedPublic(rule) => rule.source().as_text(),
        Rule::ForbiddenDependency(rule) => rule.source().as_text(),
        _ => return true,
    };
    namespace.is_empty() || in_scope(namespace, source) || in_scope(source, namespace)
}

fn rule_label(rule: &Rule) -> String {
    format!("{} ({:?})", head_of(rule).id().as_text(), kind_of(rule))
}

/// True when the module of a `module:Name` port lies in the namespace of this collector: a port of another part is
/// read by the collector of that part. An empty namespace concerns every port.
fn in_namespace(port: &str, namespace: &str) -> bool {
    let module = port.split_once(':').map_or(port, |(module, _)| module);
    namespace.is_empty() || archkeel_model::in_scope(module, namespace)
}

fn symbol_ports(contracts: &[&Contract], namespace: &str) -> Vec<String> {
    let mut found = Vec::new();
    for contract in contracts {
        if contract.components().iter().any(|component| {
            component
                .requires()
                .iter()
                .flatten()
                .flat_map(|required| required.effective_selectors())
                .any(|port| port.contains(':') && in_namespace(port, namespace))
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
                .filter(|entry| {
                    entry.as_text().contains(':') && in_namespace(entry.as_text(), namespace)
                })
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

#[derive(Serialize)]
pub(crate) struct RuleEntry {
    #[serde(flatten)]
    pub(crate) form: RuleForm,
    pub(crate) status: BTreeMap<&'static str, RuleSupport>,
    pub(crate) decides_doors: bool,
    pub(crate) window_kinds: Vec<WindowKind>,
}

#[derive(Serialize)]
pub(crate) struct BuiltIn {
    pub(crate) id: String,
    pub(crate) kind: &'static str,
    pub(crate) need: &'static str,
    pub(crate) status: BTreeMap<&'static str, RuleSupport>,
    pub(crate) decides_doors: bool,
    pub(crate) window_kinds: [WindowKind; 1],
}

#[derive(Serialize)]
pub(crate) struct Catalog {
    pub(crate) version: u8,
    pub(crate) languages: Vec<&'static str>,
    pub(crate) statuses: [RuleSupport; 5],
    pub(crate) contract_limits: BTreeMap<&'static str, Vec<ContractLimit>>,
    pub(crate) rules: Vec<RuleEntry>,
    pub(crate) built_in: [BuiltIn; 2],
    pub(crate) declarations: Vec<DeclarationForm>,
    pub(crate) window_diagnoses: &'static [WindowDiagnosis],
}

impl Catalog {
    pub(crate) fn new() -> Self {
        let builtin = FixedRuntimeLoadRule::Standalone;
        let window_support = Language::ALL.map(|profile| {
            let support = if evidence(profile, Evidence::Windows) == Availability::Unsupported {
                RuleSupport::Refused
            } else {
                RuleSupport::Decided
            };
            (profile.as_str(), support)
        });
        Self {
            version: 2,
            languages: Language::ALL
                .iter()
                .map(|profile| profile.as_str())
                .collect(),
            statuses: RuleSupport::ALL,
            contract_limits: Language::ALL
                .map(|p| (p.as_str(), Capability::contract_limits(p)))
                .into(),
            rules: rule_forms()
                .map(|form| RuleEntry {
                    status: Language::ALL
                        .map(|p| (p.as_str(), Capability::rule_support(p, form.kind)))
                        .into(),
                    decides_doors: true,
                    window_kinds: rule_window_kinds(form.kind),
                    form,
                })
                .collect(),
            built_in: [
                BuiltIn {
                    id: builtin.id(),
                    kind: FixedRuntimeLoadRule::KIND,
                    need: "Reject a runtime loader with a proved fixed target.",
                    status: window_support.into(),
                    decides_doors: true,
                    window_kinds: [WindowKind::RuntimeLoad],
                },
                BuiltIn {
                    id: builtin.windows_id(),
                    kind: FixedRuntimeLoadRule::WINDOWS_KIND,
                    need: "Require a complete inventory with no unapproved runtime window.",
                    status: window_support.into(),
                    decides_doors: false,
                    window_kinds: [WindowKind::All],
                },
            ],
            declarations: declaration_forms(),
            window_diagnoses: WindowDiagnosis::ALL,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adding_module_imports_changes_only_the_dependency_rule() {
        fn declared(items: &[Evidence], kind: RuleKind) -> RuleSupport {
            let at = |item| {
                if items.contains(&item) {
                    Availability::Always
                } else {
                    Availability::Unsupported
                }
            };
            Capability::support(
                kind,
                at(Capability::need(kind)),
                at(Evidence::DependencyGraph),
                at(Evidence::ImportSymbols),
            )
        }
        let inventory = &[Evidence::Inventory];
        let imports = &[Evidence::Inventory, Evidence::ModuleImports];
        for form in rule_forms() {
            let before = declared(inventory, form.kind);
            let after = declared(imports, form.kind);
            if form.kind == RuleKind::ForbiddenDependency {
                assert!(before == RuleSupport::Refused);
                assert!(after == RuleSupport::DirectModuleImportsOnly);
            } else {
                assert!(before == after, "{:?}", form.kind);
            }
        }
        assert!(
            declared(&[Evidence::ImportSymbols], RuleKind::ForbiddenDependency)
                == RuleSupport::Refused
        );
    }
}
