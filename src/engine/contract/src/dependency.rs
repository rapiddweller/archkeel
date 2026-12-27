// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The forbidden dependency and external dependency scope rules: their typed values and their parser.

use archkeel_facts::language::Ecosystem;
use serde::de::DeserializeOwned;

use crate::error::{invalid, Parsed};
use crate::json::{field, Json, Object};
use crate::model::{is_false, RuleHead, Selector, SelectorMatch, SourceListsPresence, TargetKind};
use crate::names::{has_text, package_identity, python_identifier};
use crate::node::FieldPresence;
use crate::read::{listed_strings, named_sources, nonempty_field, present, rule_record};
use crate::words::value_of;

record!(
    pub(crate),
    /// A rule that forbids an import of the target.
    ForbiddenDependency {
        /// The common fields of a rule.
        head: RuleHead,
        /// The selector of the modules that the rule judges.
        source: Selector,
        /// The selector of the modules that the rule names as the other side.
        target: Selector,
        /// True when an import under `TYPE_CHECKING` counts.
        include_type_checking: bool,
        /// The imported name that the rule forbids.
        #[serde(skip_serializing_if = "Option::is_none")]
        target_symbol: Option<String>,
        /// True when the rule reads written names, not inferred receiver types or execution.
        #[serde(skip_serializing_if = "is_false")]
        source_symbol_only: bool,
        /// The sources that the rule excepts by prefix.
        allowed_sources: Vec<Selector>,
        /// Whether the source selector matches by prefix or by exact name.
        #[serde(skip_serializing_if = "is_prefix")]
        source_match: SelectorMatch,
        /// Whether the target selector matches by prefix or by exact name.
        #[serde(skip_serializing_if = "is_prefix")]
        target_match: SelectorMatch,
        /// Whether the target is a module or an import namespace.
        #[serde(skip_serializing_if = "is_module")]
        target_kind: TargetKind,
        /// True when a path of imports through other modules also breaks the rule.
        #[serde(skip_serializing_if = "is_false")]
        indirect: bool,
        /// The presence of optional rule fields in the source.
        #[serde(skip)]
        presence: DependencyPresence,
    }
);

record!(
    pub(crate),
    /// A rule on where an external dependency may be imported.
    ExternalDependencyScope {
        /// The common fields of a rule.
        head: RuleHead,
        /// The external dependency that the rule names.
        dependency: Selector,
        /// The sources that the rule excepts by prefix.
        allowed_sources: Vec<Selector>,
        /// The sources that the rule excepts by exact name.
        exact_sources: Vec<Selector>,
        /// Whether the optional source lists are present.
        #[serde(skip)]
        sources_presence: SourceListsPresence,
        /// The ecosystem of the dependency. Absent, the rule reads the ecosystem of its sources (#3055).
        #[serde(skip_serializing_if = "Option::is_none")]
        ecosystem: Option<Ecosystem>,
    }
);

impl ExternalDependencyScope {
    /// The exact library source selected by the rule, if any.
    pub fn library(&self) -> Option<archkeel_facts::language::Library> {
        self.ecosystem.map(Ecosystem::library)
    }
}

record!(
    pub(crate),
    /// Presence of the optional dependency rule fields.
    DependencyPresence {
        /// The target symbol field presence.
        target_symbol: FieldPresence,
        /// The source symbol flag was written.
        source_symbol_only: bool,
        /// The allowed source list was written.
        allowed_sources: bool,
        /// The source match was written.
        source_match: bool,
        /// The target match was written.
        target_match: bool,
        /// The target kind was written.
        target_kind: bool,
        /// The indirect flag was written.
        indirect: bool,
    }
);

/// Omit defaults to preserve the amendment digests of older contracts.
fn is_prefix(value: &SelectorMatch) -> bool {
    *value == SelectorMatch::Prefix
}

fn is_module(value: &TargetKind) -> bool {
    *value == TargetKind::Module
}

pub(crate) fn forbidden_dependency(raw: &Json, label: &str) -> Parsed<ForbiddenDependency> {
    let (item, head) = rule_record(raw, crate::model::RuleKind::ForbiddenDependency, label)?;
    let include_type_checking = match present(item, "include_type_checking", label)? {
        Json::Bool(value) => *value,
        _ => {
            return Err(invalid(format!(
                "{label}.include_type_checking must be a boolean"
            )))
        }
    };
    let target_symbol = target_symbol(item, label)?;
    let source_symbol_only = match field(item, "source_symbol_only") {
        None | Some(Json::Bool(false)) => false,
        Some(Json::Bool(true)) if target_symbol.is_some() => true,
        Some(Json::Bool(true)) => {
            return Err(invalid(format!(
                "{label}.source_symbol_only needs target_symbol"
            )));
        }
        Some(_) => {
            return Err(invalid(format!(
                "{label}.source_symbol_only must be a boolean"
            )));
        }
    };
    let source = selector_name(item, "source", label)?;
    let target = selector_name(item, "target", label)?;
    let source_match = selector_word(item, "source_match", label)?;
    let target_match = selector_word(item, "target_match", label)?;
    let target_kind = selector_word(item, "target_kind", label)?;
    let indirect = indirect(item, label)?;
    if indirect && (target_symbol.is_some() || target_kind == Some(TargetKind::ImportNamespace)) {
        return Err(invalid(format!(
            "{label}.indirect needs a module target without target_symbol"
        )));
    }
    Ok(ForbiddenDependency {
        head,
        source: Selector(source),
        target: Selector(target),
        include_type_checking,
        target_symbol,
        source_symbol_only,
        allowed_sources: listed_strings(item, "allowed_sources", label)?,
        source_match: source_match.unwrap_or(SelectorMatch::Prefix),
        target_match: target_match.unwrap_or(SelectorMatch::Prefix),
        target_kind: target_kind.unwrap_or(TargetKind::Module),
        indirect,
        presence: DependencyPresence {
            target_symbol: crate::node_parse::field_presence(item, "target_symbol"),
            source_symbol_only: crate::json::has(item, "source_symbol_only"),
            allowed_sources: crate::json::has(item, "allowed_sources"),
            source_match: crate::json::has(item, "source_match"),
            target_match: crate::json::has(item, "target_match"),
            target_kind: crate::json::has(item, "target_kind"),
            indirect: crate::json::has(item, "indirect"),
        },
    })
}

/// `indirect`: absent is false; any other value must be a boolean.
fn indirect(item: &Object, label: &str) -> Parsed<bool> {
    match field(item, "indirect") {
        None => Ok(false),
        Some(Json::Bool(value)) => Ok(*value),
        Some(_) => Err(invalid(format!("{label}.indirect must be a boolean"))),
    }
}

/// `target_symbol`: absent or `null` is none, any other value must be an identifier.
fn target_symbol(item: &Object, label: &str) -> Parsed<Option<String>> {
    match field(item, "target_symbol") {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Text(symbol)) if python_identifier(symbol) => Ok(Some(symbol.clone())),
        Some(_) => Err(invalid(format!(
            "{label}.target_symbol must be an identifier"
        ))),
    }
}

/// `_selector_name`: a string with text.
fn selector_name(item: &Object, key: &str, label: &str) -> Parsed<String> {
    match present(item, key, label)? {
        Json::Text(value) if has_text(value) => Ok(value.clone()),
        Json::Text(_) => Err(invalid(format!("{label}.{key} must not be empty"))),
        _ => Err(invalid(format!("{label}.{key} must be a string"))),
    }
}

/// A selector word: `None` when absent; a present `null` or an unknown word is an error.
fn selector_word<T: DeserializeOwned>(item: &Object, key: &str, label: &str) -> Parsed<Option<T>> {
    let Some(raw) = field(item, key) else {
        return Ok(None);
    };
    let Json::Text(value) = raw else {
        return Err(invalid(format!("{label}.{key} must be a string")));
    };
    value_of(value)
        .map(Some)
        .ok_or_else(|| invalid(format!("{value:?} is not a valid {key}")))
}

pub(crate) fn external_dependency_scope(
    raw: &Json,
    label: &str,
) -> Parsed<ExternalDependencyScope> {
    let (item, head) = rule_record(raw, crate::model::RuleKind::ExternalDependencyScope, label)?;
    let dependency: String = nonempty_field(item, "dependency", label)?;
    if !python_identifier(&dependency) && !package_identity(&dependency) {
        return Err(invalid(format!(
            "{label}.dependency must be an import name or package identity"
        )));
    }
    let (allowed_sources, exact_sources) = named_sources(item, label)?;
    Ok(ExternalDependencyScope {
        head,
        dependency: Selector(dependency),
        allowed_sources,
        exact_sources,
        sources_presence: SourceListsPresence {
            allowed: crate::json::has(item, "allowed_sources"),
            exact: crate::json::has(item, "exact_sources"),
        },
        ecosystem: ecosystem(item, label)?,
    })
}

/// `ecosystem`: absent or `null` is none, as the schema allows. A registry is a word, a standard library is `{"standard": language}`.
/// The facts type reads its own words, so this crate names none of its variants (AD-359).
fn ecosystem(item: &Object, label: &str) -> Parsed<Option<Ecosystem>> {
    let value = match field(item, "ecosystem") {
        None | Some(Json::Null) => return Ok(None),
        Some(Json::Text(word)) => serde_json::Value::String(word.clone()),
        Some(Json::Object(object)) => match crate::json::entries(object).collect::<Vec<_>>()[..] {
            [(key, Json::Text(language))] => {
                let mut standard = serde_json::Map::new();
                standard.insert(key.to_owned(), serde_json::Value::String(language.clone()));
                serde_json::Value::Object(standard)
            }
            _ => serde_json::Value::Null,
        },
        Some(_) => serde_json::Value::Null,
    };
    serde_json::from_value(value).map(Some).map_err(|_| {
        invalid(format!(
            "{label}.ecosystem must be cargo, pypi, npm, pub, maven or {{\"standard\": language}}"
        ))
    })
}
