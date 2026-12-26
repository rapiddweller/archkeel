// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The capability check of the contract load: the one place that refuses a rule that the
//! configured collector cannot check in principle (AD-2260 rule 14). Missing evidence is no
//! refusal: a rule whose evidence is missing is UNKNOWN. Each branch names its profile
//! capability. The catalogue and contract admission read the same conditions.

use std::collections::BTreeMap;

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_contract::{
    declaration_forms, head_of, kind_of, rule_forms, Contract, DeclarationForm, EntityKind,
    RelationshipKind, Rule, RuleForm, RuleKind, Target,
};
use archkeel_eval::{reads_direct_module_imports, rule_window_kinds, WindowKind};
use archkeel_facts::language::{ImportEvidence, Language};
use archkeel_facts::profile_traits::Layout;
use archkeel_model::WindowDiagnosis;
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
    /// Only a direct dependency between file modules can be decided.
    DirectModuleImportsOnly,
    /// The rule needs the compiler inventory.
    CompilerFactsRequired,
}

impl RuleSupport {
    fn when(supported: bool) -> Self {
        if supported {
            Self::Decided
        } else {
            Self::Refused
        }
    }

    /// The values used in the public rule catalogue.
    pub(crate) const ALL: [Self; 5] = [
        Self::Decided,
        Self::Refused,
        Self::WithoutTargetSymbol,
        Self::CompilerFactsRequired,
        Self::DirectModuleImportsOnly,
    ];
}

/// A profile limit on a declaration outside a rule.
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ContractLimit {
    /// File syntax cannot verify UML declarations.
    SyntaxOnly,
    /// Component ports can only name modules.
    SymbolPortsRefused,
    /// The producer does not read symbol-level UML evidence.
    SymbolUmlRefused,
    /// UML import relationships need the compiler inventory.
    UmlImportsRequireCompilerFacts,
}

impl Capability {
    /// A new rule must name the evidence it reads. This does not decide a verdict.
    pub(crate) fn rule_support(language: Language, kind: RuleKind) -> RuleSupport {
        use RuleSupport::{CompilerFactsRequired, Decided, Refused, WithoutTargetSymbol};
        match kind {
            RuleKind::Limit => Decided,
            RuleKind::RootLayout | RuleKind::CompleteAssignment | RuleKind::LayerOrder => {
                RuleSupport::when(language.layout() == Layout::ProjectFiles)
            }
            RuleKind::ForbiddenConstruct => RuleSupport::when(language.construct_defaults()),
            RuleKind::UnusedPublic if !language.public_symbols() => Refused,
            RuleKind::ForbiddenDependency
            | RuleKind::UnusedPublic
            | RuleKind::CompleteRequires
            | RuleKind::SignatureConformity
            | RuleKind::InterfaceBoundary
            | RuleKind::SiblingIsolation
            | RuleKind::NoComponentCycles
            | RuleKind::ExternalDependencyScope
            | RuleKind::CompleteExternalScope => match language.imports() {
                // A written import can break these rules. Eval keeps them open without a closure.
                ImportEvidence::DirectModules
                    if matches!(
                        kind,
                        RuleKind::ForbiddenDependency
                            | RuleKind::CompleteRequires
                            | RuleKind::InterfaceBoundary
                            | RuleKind::SiblingIsolation
                            | RuleKind::NoComponentCycles
                    ) =>
                {
                    RuleSupport::DirectModuleImportsOnly
                }
                ImportEvidence::None | ImportEvidence::DirectModules => Refused,
                _ if language.written_sites_required()
                    && !matches!(
                        kind,
                        RuleKind::ForbiddenDependency
                            | RuleKind::ExternalDependencyScope
                            | RuleKind::CompleteExternalScope
                    ) =>
                {
                    CompilerFactsRequired
                }
                ImportEvidence::Modules if kind == RuleKind::ForbiddenDependency => {
                    WithoutTargetSymbol
                }
                ImportEvidence::Modules | ImportEvidence::Symbols => Decided,
            },
        }
    }

    /// The declaration limits of the selected producer.
    fn contract_limits(language: Language) -> &'static [ContractLimit] {
        use ContractLimit::{SymbolPortsRefused, SymbolUmlRefused, UmlImportsRequireCompilerFacts};
        match language.imports() {
            ImportEvidence::None | ImportEvidence::DirectModules => &[ContractLimit::SyntaxOnly],
            ImportEvidence::Modules if !language.public_symbols() => {
                &[SymbolPortsRefused, SymbolUmlRefused]
            }
            _ if language.written_sites_required() => {
                &[SymbolUmlRefused, UmlImportsRequireCompilerFacts]
            }
            ImportEvidence::Modules | ImportEvidence::Symbols => &[],
        }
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
                RuleSupport::DirectModuleImportsOnly
                    if matches!(rule, Rule::ForbiddenDependency(_))
                        && !reads_direct_module_imports(rule) =>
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
        if limits.contains(&ContractLimit::SyntaxOnly) && uml().next().is_some() {
            unsupported.push("UML comparison".to_owned());
        }
        let symbol_uml =
            limits.contains(&ContractLimit::SymbolUmlRefused) && uml_has_symbols(uml());
        if limits.contains(&ContractLimit::SymbolPortsRefused) {
            unsupported.extend(symbol_ports(contracts, namespace));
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
    pub(crate) contract_limits: BTreeMap<&'static str, &'static [ContractLimit]>,
    pub(crate) rules: Vec<RuleEntry>,
    pub(crate) built_in: [BuiltIn; 2],
    pub(crate) declarations: Vec<DeclarationForm>,
    pub(crate) window_diagnoses: &'static [WindowDiagnosis],
}

impl Catalog {
    pub(crate) fn new() -> Self {
        let builtin = FixedRuntimeLoadRule::Standalone;
        let window_support: BTreeMap<_, _> = Language::all()
            .map(|language| {
                (
                    language.as_str(),
                    RuleSupport::when(language.runtime_windows()),
                )
            })
            .collect();
        Self {
            version: 2,
            languages: Language::all().map(|language| language.as_str()).collect(),
            statuses: RuleSupport::ALL,
            contract_limits: Language::all()
                .map(|p| (p.as_str(), Capability::contract_limits(p)))
                .collect(),
            rules: rule_forms()
                .map(|form| RuleEntry {
                    status: Language::all()
                        .map(|p| (p.as_str(), Capability::rule_support(p, form.kind)))
                        .collect(),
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
                    status: window_support.clone(),
                    decides_doors: true,
                    window_kinds: [WindowKind::RuntimeLoad],
                },
                BuiltIn {
                    id: builtin.windows_id(),
                    kind: FixedRuntimeLoadRule::WINDOWS_KIND,
                    need: "Require a complete inventory with no unapproved runtime window.",
                    status: window_support,
                    decides_doors: false,
                    window_kinds: [WindowKind::All],
                },
            ],
            declarations: declaration_forms(),
            window_diagnoses: WindowDiagnosis::ALL,
        }
    }
}
