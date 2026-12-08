// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The rule kind and the parser of each kind.

use crate::construct::forbidden_construct;
use crate::dependency::{external_dependency_scope, forbidden_dependency};
use crate::error::{invalid, ErrorKind, ParseError, Parsed};
use crate::json::{field, Json};
use crate::model::RuleKind;
use crate::read::object;
use crate::rule::Rule;
use crate::structure::{
    complete_requires, interface_boundary, layer_order, no_component_cycles, root_layout,
    sibling_isolation, signature_conformity, source_rule,
};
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
        "symbol_placement" => {
            "use component packages and exact_modules to declare module ownership"
        }
        "boundary_types" => {
            "use public to declare the interface and a type checker to check its types"
        }
        "call_owner" => {
            "use requires and public to restrict written dependencies across components"
        }
        "forbidden_call_argument" => "check arguments with a language-specific lint rule",
        "protocol_declarations" => "check protocol declarations with a language-specific lint rule",
        "bounded_numeric_operand" => "check numeric bounds in the code and its tests",
        "catalog_argument" | "catalog_use" => "check catalog values in the code and its tests",
        "source_ownership" => {
            "use component packages and exact_modules to declare module ownership"
        }
        "forbidden_effect_under_condition" => "check conditional effects in the code and its tests",
        _ => return None,
    })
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
    UnusedPublic => crate::unused_public::unused_public(raw, label).map(Rule::UnusedPublic),
    SignatureConformity => signature_conformity(raw, label).map(Rule::SignatureConformity),
}
