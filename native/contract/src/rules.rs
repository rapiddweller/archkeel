// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The rule kind, the version gates of the rule features and the parser of each kind.

use crate::boundary::{boundary_types, protocol_declarations};
use crate::construct::forbidden_construct;
use crate::dependency::{allowed_dependency, external_dependency_scope, forbidden_dependency};
use crate::error::{invalid, ErrorKind, ParseError, Parsed};
use crate::json::{field, has, Json};
use crate::model::RuleKind;
use crate::python_rules::{
    bounded_numeric_operand, call_owner, catalog_argument, catalog_use, forbidden_call_argument,
    forbidden_effect_under_condition, source_ownership, symbol_placement,
};
use crate::read::object;
use crate::rule::Rule;
use crate::structure::{
    complete_requires, interface_boundary, layer_order, no_component_cycles, root_layout,
    sibling_isolation, source_rule,
};
use crate::version::{supports, ContractVersion, Feature};
use crate::words::value_of;

/// `_rule_kind`.
pub(crate) fn rule_kind(raw: &Json, label: &str) -> Parsed<RuleKind> {
    let rule = object(raw, label)?;
    let Some(Json::Text(word)) = field(rule, "kind") else {
        return Err(invalid(format!("{label}.kind is unsupported")));
    };
    if let Some(hint) = retired_rule_hint(word) {
        let site = match field(rule, "id") {
            Some(Json::Text(id)) => format!("{label} ({id})"),
            _ => label.to_owned(),
        };
        return Err(ParseError {
            kind: ErrorKind::Retired,
            message: format!("{site}.kind {word}: removed in 5.0; {hint}"),
        });
    }
    value_of(word).ok_or_else(|| invalid(format!("{label}.kind is unsupported")))
}

fn retired_rule_hint(word: &str) -> Option<&'static str> {
    Some(match word {
        "allowed_dependency" => "declare written dependencies with requires and public",
        "symbol_placement" => "use component packages and exact_modules to declare module ownership",
        "boundary_types" => "use public to declare the interface and a type checker to check its types",
        "call_owner" => "use requires and public to restrict written dependencies across components",
        "forbidden_call_argument" => "check arguments with a language-specific lint rule",
        "protocol_declarations" => "check protocol declarations with a language-specific lint rule",
        "bounded_numeric_operand" => "check numeric bounds in the code and its tests",
        "catalog_argument" | "catalog_use" => "check catalog values in the code and its tests",
        "source_ownership" => "use component packages and exact_modules to declare module ownership",
        "forbidden_effect_under_condition" => "check conditional effects in the code and its tests",
        _ => return None,
    })
}

/// A rule kind that needs a feature, and the message when the version lacks it.
pub(crate) const KIND_GATES: [(RuleKind, Feature, &str); 11] = [
    (
        RuleKind::FileSize,
        Feature::FileSize,
        "file_size requires contract schema_version 3.26.0",
    ),
    (
        RuleKind::BoundedNumericOperand,
        Feature::BoundedNumericOperand,
        "bounded_numeric_operand requires contract schema_version 3.8.0",
    ),
    (
        RuleKind::CallOwner,
        Feature::CallOwner,
        "call_owner requires contract schema_version 3.7.0",
    ),
    (
        RuleKind::ProtocolDeclarations,
        Feature::ProtocolDeclarations,
        "protocol_declarations requires contract schema_version 3.9.0",
    ),
    (
        RuleKind::ForbiddenCallArgument,
        Feature::ForbiddenCallArgument,
        "forbidden_call_argument requires contract schema_version 3.10.0",
    ),
    (
        RuleKind::CatalogArgument,
        Feature::Catalog,
        "catalog rules require contract schema_version 3.14.0",
    ),
    (
        RuleKind::CatalogUse,
        Feature::Catalog,
        "catalog rules require contract schema_version 3.14.0",
    ),
    (
        RuleKind::ForbiddenEffectUnderCondition,
        Feature::GuardedEffect,
        "forbidden_effect_under_condition requires contract schema_version 3.13.0",
    ),
    (
        RuleKind::LayerOrder,
        Feature::Layers,
        "layer_order requires contract schema_version 2.3.0",
    ),
    (
        RuleKind::SourceOwnership,
        Feature::SourceOwnership,
        "source_ownership requires contract schema_version 3.12.0",
    ),
    (
        RuleKind::UnusedPublic,
        Feature::UnusedPublic,
        "unused_public requires contract schema_version 3.16.0",
    ),
];

/// A rule field that needs a feature, whatever the kind of the rule.
pub(crate) const FIELD_GATES: [(&str, Feature, &str); 7] = [
    (
        "indirect",
        Feature::IndirectDependency,
        "indirect requires contract schema_version 3.21.0",
    ),
    (
        "source_symbol_only",
        Feature::SourceSymbolOnly,
        "source_symbol_only requires contract schema_version 3.19.0",
    ),
    (
        "selector",
        Feature::ConstructSelector,
        "construct selectors require contract schema_version 3.11.0",
    ),
    (
        "source_match",
        Feature::ModuleSelectors,
        "dependency module selectors require contract schema_version 3.4.0",
    ),
    (
        "target_match",
        Feature::ModuleSelectors,
        "dependency module selectors require contract schema_version 3.4.0",
    ),
    (
        "target_kind",
        Feature::ImportNamespaces,
        "import namespace targets require contract schema_version 3.5.0",
    ),
    (
        "module_object_grants",
        Feature::ModuleObjectGrants,
        "module_object_grants require contract schema_version 3.6.0",
    ),
];

/// The version gates that Python checks after the kinds and before it parses a rule.
pub(crate) fn check_rule_features(
    version: ContractVersion,
    rules: &[Json],
    kinds: &[RuleKind],
) -> Parsed<()> {
    for (kind, feature, message) in KIND_GATES {
        if !supports(version, feature) && kinds.contains(&kind) {
            return Err(invalid(message));
        }
    }
    for (key, feature, message) in FIELD_GATES {
        if supports(version, feature) {
            continue;
        }
        for (index, raw) in rules.iter().enumerate() {
            if has(object(raw, &format!("rules[{index}]"))?, key) {
                return Err(invalid(message));
            }
        }
    }
    Ok(())
}

macro_rules! rule_parsers {
    ($raw:ident, $label:ident, $kind:ident; $($variant:ident => $parse:expr),+ $(,)?) => {
        /// The kinds accepted by the parser, in catalogue order.
        pub(crate) const PARSERS: &[RuleKind] = &[$(RuleKind::$variant),+];

        /// Parse one rule of a validated kind.
        pub(crate) fn parse_rule($raw: &Json, $label: &str, $kind: RuleKind) -> Parsed<Rule> {
            match $kind {
                $(RuleKind::$variant => $parse),+
            }
        }
    };
}

rule_parsers! {
    raw, label, kind;
    FileSize => crate::file_size::parse(raw, label).map(Rule::FileSize),
    ForbiddenDependency => forbidden_dependency(raw, label).map(Rule::ForbiddenDependency),
    AllowedDependency => allowed_dependency(raw, label).map(Rule::AllowedDependency),
    ForbiddenConstruct => forbidden_construct(raw, label).map(Rule::ForbiddenConstruct),
    ExternalDependencyScope => external_dependency_scope(raw, label).map(Rule::ExternalDependencyScope),
    CompleteAssignment => source_rule(raw, label, kind).map(Rule::CompleteAssignment),
    RootLayout => root_layout(raw, label).map(Rule::RootLayout),
    CompleteExternalScope => source_rule(raw, label, kind).map(Rule::CompleteExternalScope),
    CompleteRequires => complete_requires(raw, label).map(Rule::CompleteRequires),
    LayerOrder => layer_order(raw, label).map(Rule::LayerOrder),
    NoComponentCycles => no_component_cycles(raw, label).map(Rule::NoComponentCycles),
    InterfaceBoundary => interface_boundary(raw, label).map(Rule::InterfaceBoundary),
    SiblingIsolation => sibling_isolation(raw, label).map(Rule::SiblingIsolation),
    SymbolPlacement => symbol_placement(raw, label).map(Rule::SymbolPlacement),
    SourceOwnership => source_ownership(raw, label).map(Rule::SourceOwnership),
    BoundaryTypes => boundary_types(raw, label).map(Rule::BoundaryTypes),
    ProtocolDeclarations => protocol_declarations(raw, label).map(Rule::ProtocolDeclarations),
    CallOwner => call_owner(raw, label).map(Rule::CallOwner),
    BoundedNumericOperand => bounded_numeric_operand(raw, label).map(Rule::BoundedNumericOperand),
    ForbiddenCallArgument => forbidden_call_argument(raw, label).map(Rule::ForbiddenCallArgument),
    CatalogArgument => catalog_argument(raw, label).map(Rule::CatalogArgument),
    CatalogUse => catalog_use(raw, label).map(Rule::CatalogUse),
    ForbiddenEffectUnderCondition => {
        forbidden_effect_under_condition(raw, label).map(Rule::ForbiddenEffectUnderCondition)
    },
    UnusedPublic => crate::unused_public::unused_public(raw, label).map(Rule::UnusedPublic),
}

/// The version gates of the allowed boundary positions, after Python parses every rule.
pub(crate) fn check_boundary_features(version: ContractVersion, rules: &[Rule]) -> Parsed<()> {
    let positions = rules.iter().flat_map(|rule| match rule {
        Rule::BoundaryTypes(rule) => rule.allowed_positions.as_slice(),
        _ => &[],
    });
    for position in positions {
        let gates = [
            (position.alias_body.is_some(), ContractVersion::V3_0, "alias_body requires contract schema_version 3.0.0"),
            (position.key_alias_body.is_some(), ContractVersion::V3_1, "key_alias_body requires contract schema_version 3.1.0"),
            (position.literal_mapping_arm.is_some(), ContractVersion::V3_2, "literal_mapping_arm requires contract schema_version 3.2.0"),
            (
                position.native_mapping
                    || (position.literal_mapping_arm.is_some() && position.container_depth.is_some()),
                ContractVersion::V3_3,
                "native_mapping and literal-arm object values require contract schema_version 3.3.0",
            ),
        ];
        if let Some((_, _, message)) = gates
            .iter()
            .find(|(used, first, _)| *used && version < *first)
        {
            return Err(invalid(*message));
        }
    }
    Ok(())
}
