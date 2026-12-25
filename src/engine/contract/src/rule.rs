// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! One rule of the contract: a closed enum of rule kinds.

use crate::dependency::{ExternalDependencyScope, ForbiddenDependency};
use crate::effect::{construct_effect, ContractMode, RuleEffect};
use crate::limit::Limit;
use crate::model::{
    CompleteRequires, ComponentLabel, InterfaceBoundary, LayerOrder, NoComponentCycles, RootLayout,
    RuleHead, RuleKind, SiblingIsolation, SignatureConformity, SourceRule,
};
use crate::model_constructs::ForbiddenConstruct;
use crate::unused_public::UnusedPublic;

/// Declare the rule enum, its kind, its head and its body from one list of (variant, value type)
/// pairs. The call passes the visibility of the body (the crate), so the definition names no
/// `crate` that the scan cannot place.
macro_rules! rules {
    ($inner:vis, $($(#[$vdoc:meta])* $variant:ident($value:ty)),* $(,)?) => {
        /// One rule. Each variant holds the fields of its kind.
        #[derive(Clone, Debug, PartialEq, Eq, ::serde::Serialize, ::schemars::JsonSchema)]
        #[serde(tag = "kind", content = "value", rename_all = "snake_case")]
        pub enum Rule {
            $($(#[$vdoc])* $variant($value)),*
        }

        /// The kind of a rule.
        pub fn kind_of(rule: &Rule) -> RuleKind {
            match rule {
                $(Rule::$variant(_) => RuleKind::$variant),*
            }
        }

        /// The fields of a rule without its kind, in the order of its type.
        $inner fn body_of(rule: &Rule) -> ::serde_json::Value {
            match rule {
                $(Rule::$variant(value) => ::serde_json::to_value(value).unwrap_or_default()),*
            }
        }

        /// The fields that each rule holds.
        pub fn head_of(rule: &Rule) -> &RuleHead {
            match rule {
                $(Rule::$variant(value) => &value.head),*
            }
        }
    };
}

rules!(
    pub(crate),
    /// A rule on a measured value of each selected file.
    Limit(Limit),
    /// A rule on an import that is forbidden.
    ForbiddenDependency(ForbiddenDependency),
    /// A rule on a written construct that is forbidden.
    ForbiddenConstruct(ForbiddenConstruct),
    /// A rule on where an external dependency may be imported.
    ExternalDependencyScope(ExternalDependencyScope),
    /// A rule that each module has one owner.
    CompleteAssignment(SourceRule),
    /// A rule on the children of a root.
    RootLayout(RootLayout),
    /// A rule that each external import is declared.
    CompleteExternalScope(SourceRule),
    /// A rule that each import is a declared requirement.
    CompleteRequires(CompleteRequires),
    /// A rule on the order of layers.
    LayerOrder(LayerOrder),
    /// A rule that no cycle exists.
    NoComponentCycles(NoComponentCycles),
    /// A rule on what an interface exposes.
    InterfaceBoundary(InterfaceBoundary),
    /// A rule that siblings do not import each other.
    SiblingIsolation(SiblingIsolation),
    /// A rule that each public name of a component has a user in another component.
    UnusedPublic(UnusedPublic),
    /// A rule that a declared signature agrees with the measured signature.
    SignatureConformity(SignatureConformity),
);

/// The explicit component list of a rule, when declared.
pub fn rule_components(rule: &Rule) -> Option<&[ComponentLabel]> {
    match rule {
        Rule::NoComponentCycles(rule) => rule.components.as_deref(),
        Rule::LayerOrder(rule) => rule.components.as_deref(),
        // A new kind with `components` must be named here: else an unknown component is not refused.
        Rule::Limit(_)
        | Rule::ForbiddenDependency(_)
        | Rule::ForbiddenConstruct(_)
        | Rule::ExternalDependencyScope(_)
        | Rule::CompleteAssignment(_)
        | Rule::RootLayout(_)
        | Rule::CompleteExternalScope(_)
        | Rule::CompleteRequires(_)
        | Rule::InterfaceBoundary(_)
        | Rule::SiblingIsolation(_)
        | Rule::UnusedPublic(_)
        | Rule::SignatureConformity(_) => None,
    }
}

/// Whether this declaration participates in verification.
pub fn is_binding(rule: &Rule) -> bool {
    matches!(head_of(rule).effect, None | Some(RuleEffect::Enforce))
}

impl Rule {
    /// The five fixed construct checks for a namespace of a profile with construct defaults.
    pub fn construct_defaults(
        source: &str,
        profile: &str,
        mode: Option<ContractMode>,
    ) -> Vec<Self> {
        use crate::fixed_runtime_load::PYTHON_POLICY;
        use crate::model::Selector;
        use crate::model::{DecidedBy, ItemId, SourceListsPresence};
        use crate::model_constructs::ConstructKind;
        let effect = construct_effect(mode);
        let defaults = [
            ConstructKind::Getattr,
            ConstructKind::Hasattr,
            ConstructKind::Setattr,
            ConstructKind::Delattr,
            ConstructKind::StringLiteralCompare,
        ];
        defaults
            .into_iter()
            .map(|kind| {
                Rule::ForbiddenConstruct(ForbiddenConstruct {
                    head: RuleHead {
                        effect,
                        id: ItemId(format!("{PYTHON_POLICY}/{source}/{}", kind.word())),
                        rationale: "Use typed values and direct attribute access.".to_owned(),
                        provenance: Vec::new(),
                        decided_by: DecidedBy::Architect,
                    },
                    source: Selector(source.to_owned()),
                    origin_profile: Some(profile.to_owned()),
                    constructs: vec![kind],
                    allowed_sources: Vec::new(),
                    exact_sources: Vec::new(),
                    allowed_type_ignores: Vec::new(),
                    selector: None,
                    sources_presence: SourceListsPresence {
                        allowed: false,
                        exact: false,
                    },
                    type_ignores_present: false,
                })
            })
            .collect()
    }
}
