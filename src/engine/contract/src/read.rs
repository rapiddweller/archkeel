// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The field readers of the Python grammar (`_contract_fields`, `_nonempty`, `_contract_strings`
//! and the others). Python `item.get(key)` reads an absent key and `null` the same; `has` tells
//! them apart, as `_has_field` does.

use crate::error::{invalid, Parsed};
use crate::json::{field, has, keys, Json, Object};
use crate::model::{wrap_all, DecidedBy, ItemId, RuleHead, Selector, Wrap};
use crate::names::has_text;
use crate::words::value_of;

/// The value of a JSON variant, or the error "`label` must be `what`".
fn shaped<T>(value: Option<T>, label: &str, what: &str) -> Parsed<T> {
    value.ok_or_else(|| invalid(format!("{label} must be {what}")))
}

/// `_object`.
pub(crate) fn object<'a>(raw: &'a Json, label: &str) -> Parsed<&'a Object> {
    let found = match raw {
        Json::Object(object) => Some(object),
        _ => None,
    };
    shaped(found, label, "an object")
}

/// `_contract_fields`: each required key is present, and no key is outside both lists.
pub(crate) fn fields<'a>(
    raw: &'a Json,
    required: &[&str],
    optional: &[&str],
    label: &str,
) -> Parsed<&'a Object> {
    let item = object(raw, label)?;
    // The first key that is outside both lists, or the first required key that is absent, is named.
    let unknown = keys(item).find(|key| !required.contains(key) && !optional.contains(key));
    let absent = required.iter().find(|key| !has(item, key));
    match (unknown, absent) {
        (None, None) => Ok(item),
        (Some(key), _) => Err(invalid(format!(
            "{label} fields mismatch: unknown field `{key}`"
        ))),
        (None, Some(key)) => Err(invalid(format!(
            "{label} fields mismatch: missing field `{key}`"
        ))),
    }
}

/// The value of a key that `fields` has proved present.
pub(crate) fn present<'a>(item: &'a Object, key: &str, label: &str) -> Parsed<&'a Json> {
    field(item, key).ok_or_else(|| invalid(format!("{label}.{key} is missing")))
}

/// Python `item.get(key)`: `None` for an absent key and for `null`.
pub(crate) fn given<'a>(item: &'a Object, key: &str) -> Option<&'a Json> {
    field(item, key).filter(|value| !matches!(value, Json::Null))
}

/// `_string`.
pub(crate) fn text<'a>(raw: &'a Json, label: &str) -> Parsed<&'a str> {
    let found = match raw {
        Json::Text(value) => Some(value.as_str()),
        _ => None,
    };
    shaped(found, label, "a string")
}

/// `_nonempty`: a string with a character that is not white space.
pub(crate) fn nonempty<T: Wrap>(raw: &Json, label: &str) -> Parsed<T> {
    let value = text(raw, label)?;
    if has_text(value) {
        Ok(T::wrap(value.to_owned()))
    } else {
        Err(invalid(format!("{label} must not be empty")))
    }
}

/// `_nonempty` of a key that `fields` has proved present.
pub(crate) fn nonempty_field<T: Wrap>(item: &Object, key: &str, label: &str) -> Parsed<T> {
    nonempty(present(item, key, label)?, &format!("{label}.{key}"))
}

/// `_strings`: an array of strings.
fn strings(raw: &Json, label: &str) -> Parsed<Vec<String>> {
    let items = match raw {
        Json::Array(items) => items,
        _ => return Err(invalid(format!("{label} must be a string array"))),
    };
    items
        .iter()
        .map(|item| match item {
            Json::Text(value) => Ok(value.clone()),
            _ => Err(invalid(format!("{label} must be a string array"))),
        })
        .collect()
}

/// Whether an item equals an item before it.
pub(crate) fn repeats<T: PartialEq>(items: &[T]) -> bool {
    items
        .iter()
        .enumerate()
        .any(|(index, item)| items.iter().take(index).any(|seen| seen == item))
}

/// `_contract_strings`: unique strings that are not empty, and at least one when `required`.
pub(crate) fn contract_strings<T: Wrap>(raw: &Json, label: &str, required: bool) -> Parsed<Vec<T>> {
    let values = strings(raw, label)?;
    if required && values.is_empty() {
        return Err(invalid(format!("{label} must not be empty")));
    }
    if repeats(&values) || values.iter().any(|value| !has_text(value)) {
        return Err(invalid(format!(
            "{label} must contain unique non-empty strings"
        )));
    }
    Ok(wrap_all(values))
}

/// `_contract_strings` of a key that `fields` has proved present.
pub(crate) fn strings_field<T: Wrap>(
    item: &Object,
    key: &str,
    label: &str,
    required: bool,
) -> Parsed<Vec<T>> {
    contract_strings(
        present(item, key, label)?,
        &format!("{label}.{key}"),
        required,
    )
}

/// `_contract_strings(item.get(key, []))`: an absent key is empty, `null` is an error.
pub(crate) fn listed_strings<T: Wrap>(item: &Object, key: &str, label: &str) -> Parsed<Vec<T>> {
    match field(item, key) {
        Some(value) => contract_strings(value, &format!("{label}.{key}"), false),
        None => Ok(Vec::new()),
    }
}

/// `item.get(key, default)` that must be a Boolean: `null` is an error.
pub(crate) fn flag(item: &Object, key: &str, default: bool, label: &str) -> Parsed<bool> {
    match field(item, key) {
        None => Ok(default),
        Some(Json::Bool(value)) => Ok(*value),
        Some(_) => Err(invalid(format!("{label}.{key} must be a boolean"))),
    }
}

/// An integer of at least 1 that is not a Boolean.
pub(crate) fn positive(raw: &Json, label: &str) -> Parsed<u64> {
    match raw {
        Json::Int(value) if *value >= 1 => u64::try_from(*value)
            .map_err(|_| invalid(format!("{label} must be a positive integer"))),
        _ => Err(invalid(format!("{label} must be a positive integer"))),
    }
}

/// `_count`: an integer of at least 0 that is not a Boolean.
pub(crate) fn count(raw: &Json, label: &str) -> Parsed<u64> {
    match raw {
        Json::Int(value) => u64::try_from(*value).ok(),
        _ => None,
    }
    .ok_or_else(|| invalid(format!("{label} must be a non-negative integer")))
}

/// `_decided_by`.
pub(crate) fn decided_by(raw: &Json, label: &str) -> Parsed<DecidedBy> {
    let value: String = nonempty(raw, label)?;
    value_of(&value).ok_or_else(|| invalid(format!("{label} must be architect or agent")))
}

/// `_contract_record`: the fields with `id` and `provenance`, the id and the provenance.
pub(crate) const RECORD_FIELDS: [&str; 2] = ["id", "provenance"];
pub(crate) const RULE_FIELDS: [&str; 3] = ["kind", "rationale", "decided_by"];

const TYPE_CHECKING: &[&str] = &["include_type_checking"];

impl crate::model::RuleKind {
    pub(crate) fn measures(self) -> bool {
        match self {
            Self::Limit => true,
            Self::ForbiddenDependency
            | Self::ForbiddenConstruct
            | Self::ExternalDependencyScope
            | Self::CompleteAssignment
            | Self::RootLayout
            | Self::CompleteExternalScope
            | Self::CompleteRequires
            | Self::LayerOrder
            | Self::NoComponentCycles
            | Self::InterfaceBoundary
            | Self::SiblingIsolation
            | Self::UnusedPublic
            | Self::SignatureConformity => false,
        }
    }
}

pub(crate) fn rule_fields(
    kind: crate::model::RuleKind,
) -> (&'static [&'static str], Vec<&'static str>) {
    use crate::model::RuleKind as K;
    let (required, optional): (&[&str], &[&str]) = match kind {
        K::Limit => (&["metric", "unit", "max", "source"], &["applications"]),
        K::ForbiddenDependency => (
            &["source", "target", "include_type_checking"],
            &[
                "target_symbol",
                "source_symbol_only",
                "allowed_sources",
                "source_match",
                "target_match",
                "target_kind",
                "indirect",
            ],
        ),
        K::ForbiddenConstruct => (
            &["source", "constructs"],
            &[
                "allowed_sources",
                "exact_sources",
                "allowed_type_ignores",
                "selector",
            ],
        ),
        K::ExternalDependencyScope => (
            &["dependency"],
            &["allowed_sources", "exact_sources", "ecosystem"],
        ),
        K::CompleteAssignment | K::CompleteExternalScope => (&["source"], &[]),
        K::RootLayout => (&["root", "allowed_children"], &[]),
        K::CompleteRequires => (&[], TYPE_CHECKING),
        K::LayerOrder => (&["layers"], &["components"]),
        K::NoComponentCycles => (&[], &["level", "components"]),
        K::InterfaceBoundary => (&[], &["include_type_checking", "module_object_grants"]),
        K::SiblingIsolation => (&["members"], TYPE_CHECKING),
        K::UnusedPublic => (&["source"], &["item_kinds", "external_users"]),
        K::SignatureConformity => (&[], &[]),
    };
    (
        required,
        optional.iter().copied().chain(["effect"]).collect(),
    )
}

pub(crate) fn record<'a>(
    raw: &'a Json,
    required: &[&str],
    optional: &[&str],
    label: &str,
) -> Parsed<(&'a Object, ItemId, Vec<String>)> {
    let mut all = required.to_vec();
    all.extend(RECORD_FIELDS);
    let item = fields(raw, &all, optional, label)?;
    let provenance = strings_field(item, "provenance", label, true)?;
    let id = nonempty_field(item, "id", label)?;
    Ok((item, ItemId(id), provenance))
}

/// The record of a rule: its fields with `kind`, `rationale` and `decided_by`, and its head.
pub(crate) fn rule_record<'a>(
    raw: &'a Json,
    kind: crate::model::RuleKind,
    label: &str,
) -> Parsed<(&'a Object, RuleHead)> {
    let (required, optional) = rule_fields(kind);
    let mut all = required.to_vec();
    all.extend(RULE_FIELDS);
    let (item, id, provenance) = record(raw, &all, &optional, label)?;
    if crate::fixed_runtime_load::FixedRuntimeLoadRule::reserves(id.as_text()) {
        return Err(invalid(format!("{label}.id is reserved: {}", id.as_text())));
    }
    let decided = present(item, "decided_by", label)?;
    let effect = field(item, "effect")
        .map(|raw| {
            let word: String = nonempty(raw, &format!("{label}.effect"))?;
            value_of(&word)
                .ok_or_else(|| invalid(format!("{label}.effect must be measure, warn or enforce")))
        })
        .transpose()?;
    if effect == Some(crate::effect::RuleEffect::Measure) && !kind.measures() {
        return Err(invalid(format!(
            "{label}.effect measure requires kind limit"
        )));
    }
    let head = RuleHead {
        effect,
        id,
        rationale: nonempty_field(item, "rationale", label)?,
        provenance,
        decided_by: decided_by(decided, &format!("{label}.decided_by"))?,
    };
    Ok((item, head))
}

/// `allowed_sources` and `exact_sources`, each empty when absent.
pub(crate) fn listed_sources(item: &Object, label: &str) -> Parsed<(Vec<Selector>, Vec<Selector>)> {
    Ok((
        listed_strings(item, "allowed_sources", label)?,
        listed_strings(item, "exact_sources", label)?,
    ))
}

/// `listed_sources` where at least one of the two lists must name a source.
pub(crate) fn named_sources(item: &Object, label: &str) -> Parsed<(Vec<Selector>, Vec<Selector>)> {
    let (allowed, exact) = listed_sources(item, label)?;
    if allowed.is_empty() && exact.is_empty() {
        return Err(invalid(format!(
            "{label} must name allowed_sources or exact_sources"
        )));
    }
    Ok((allowed, exact))
}

/// The items of the array that a declaration key holds, or none for an absent key.
pub(crate) fn declared_items<'a>(object: &'a Object, key: &str) -> Parsed<Option<&'a Vec<Json>>> {
    let items = match field(object, key) {
        None => return Ok(None),
        Some(Json::Array(items)) => items,
        Some(_) => {
            return Err(invalid(format!(
                "contract.declarations.{key} must be an array"
            )))
        }
    };
    Ok(Some(items))
}
