// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `parse_contract`: the checks run in the order of the Python parser, so that the first error
//! has the same kind in both parsers.

use crate::budgets::check_interface_budgets;
use crate::component::parse_component;
use crate::declarations::{budgets, declarations_object, finish, later_records, record_ids};
use crate::document::{classify, Contract, ParsedContract};
use crate::error::{invalid, ErrorKind, ParseError, Parsed};
use crate::graph::check_declared_graph;
use crate::json::{field, read, Json};
use crate::model::{Component, ComponentLabel, ContractDigest, ItemId};
use crate::model_declarations::Declarations;
use crate::read::{fields, given, nonempty, present, repeats};
use crate::rule::{head_of, Rule};
use crate::rules::{check_rule_features, parse_rule, rule_kind};
use crate::version::{version_of, ContractVersion};

/// Parse contract bytes. The bytes are the whole file; this crate reads no file. A contract whose
/// components mount inside contracts comes back as `ParsedContract::NeedsTree`: it is complete
/// only after the tree assembly of the inside contracts has checked the mounted contracts.
pub fn parse(bytes: &[u8]) -> Result<ParsedContract, ParseError> {
    parse_file(bytes).map(classify)
}

#[cfg(feature = "test-parse-count")]
thread_local! {
    static PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The number of parser calls on this test thread.
#[cfg(feature = "test-parse-count")]
pub fn parse_count() -> usize {
    PARSES.get()
}

/// Parse the bytes of one contract file, without its inside tree. The digest of the contract is
/// the SHA-256 of these bytes. The tree assembly reads each file of the tree with this function.
pub(crate) fn parse_file(bytes: &[u8]) -> Result<Contract, ParseError> {
    #[cfg(feature = "test-parse-count")]
    PARSES.with(|count| count.set(count.get() + 1));
    let raw = read(bytes)?;
    let root = fields(
        &raw,
        &["schema_version", "components", "rules"],
        &["$schema", "declarations"],
        "contract",
    )?;
    reject_retired(root)?;
    let version = schema_version(present(root, "schema_version", "contract")?)?;
    let (Json::Array(components_raw), Json::Array(rules_raw)) = (
        present(root, "components", "contract")?,
        present(root, "rules", "contract")?,
    ) else {
        return Err(invalid("contract components and rules must be arrays"));
    };
    let declared = given(root, "declarations")
        .map(declarations_object)
        .transpose()?;
    let components = components_raw
        .iter()
        .enumerate()
        .map(|(index, value)| parse_component(value, &format!("components[{index}]"), version))
        .collect::<Parsed<Vec<_>>>()?;
    let records = declared
        .map(|object| later_records(object, version))
        .transpose()?;
    let rules = parse_rules(version, rules_raw)?;
    check_labels(&components)?;
    check_rule_components(&components, &rules)?;
    let (facades, pairs) = records.as_ref().map(budgets).unwrap_or_default();
    check_interface_budgets(&components, &rules, facades, pairs)?;
    check_unique_ids(&components, records.as_ref(), &rules)?;
    let schema = given(root, "$schema")
        .map(|value| nonempty(value, "contract.$schema"))
        .transpose()?;
    let declarations = match (declared, records) {
        (Some(object), Some(records)) => Some(finish(object, records)?),
        _ => None,
    };
    if let Some(declarations) = &declarations {
        if let Some(target) = &declarations.uml {
            check_declared_graph(&components, &rules, declarations, target)?;
        }
    }
    Ok(Contract {
        version,
        schema,
        components,
        rules,
        declarations,
        digest: ContractDigest::of_bytes(bytes),
        mount: None,
    })
}

fn reject_retired(root: &crate::json::Object) -> Parsed<()> {
    let fields = [
        (true, "role", "express boundaries with requires and public"),
        (true, "namespace", "use packages for component ownership"),
        (
            true,
            "capability_id",
            "document the capability outside the contract",
        ),
        (
            false,
            "spot_owners",
            "document ownership outside the contract",
        ),
        (false, "paths", "express written dependencies with requires"),
        (
            false,
            "modules",
            "express ownership with packages and exact_modules",
        ),
        (
            false,
            "public_commands",
            "document commands outside the contract",
        ),
        (
            false,
            "review_scopes",
            "use rule selectors for checked scope",
        ),
        (
            false,
            "capabilities",
            "document capabilities outside the contract",
        ),
        (
            false,
            "context_roots",
            "use scan roots to set the checked scope",
        ),
        (
            false,
            "context_roots_provenance",
            "document scan roots outside the contract",
        ),
    ];
    let components = match field(root, "components") {
        Some(Json::Array(items)) => items.as_slice(),
        _ => &[],
    };
    let declarations = match field(root, "declarations") {
        Some(Json::Object(item)) => Some(item),
        _ => None,
    };
    for (component_field, name, hint) in fields {
        let found = if component_field {
            components
                .iter()
                .any(|value| matches!(value, Json::Object(item) if field(item, name).is_some()))
        } else {
            declarations.is_some_and(|item| field(item, name).is_some())
        };
        if found {
            return Err(crate::error::ParseError {
                kind: crate::error::ErrorKind::Retired,
                message: format!("{name}: removed in 5.0; {hint}"),
            });
        }
    }
    Ok(())
}

/// Check the rule kinds and feature gates before parsing the rule bodies.
pub(crate) fn parse_rules(version: ContractVersion, rules_raw: &[Json]) -> Parsed<Vec<Rule>> {
    let kinds = rules_raw
        .iter()
        .enumerate()
        .map(|(index, value)| rule_kind(value, &format!("rules[{index}]")))
        .collect::<Parsed<Vec<_>>>()?;
    check_rule_features(version, rules_raw, &kinds)?;
    rules_raw
        .iter()
        .zip(&kinds)
        .enumerate()
        .map(|(index, (value, kind))| parse_rule(value, &format!("rules[{index}]"), *kind))
        .collect()
}

/// Any failure to read the version is a version error, as in Python.
fn schema_version(raw: &Json) -> Parsed<ContractVersion> {
    let text = match raw {
        Json::Text(text) => Some(text.as_str()),
        _ => None,
    };
    text.and_then(version_of).ok_or_else(|| ParseError {
        kind: ErrorKind::Version,
        message: format!("contract.schema_version {raw:?} is not a known version"),
    })
}

fn input(pointer: String, message: String) -> ParseError {
    ParseError {
        kind: ErrorKind::Input,
        message: format!("{pointer}: {message}"),
    }
}

/// A label is unique, and each `requires` entry names a label of this contract.
fn check_labels(components: &[Component]) -> Parsed<()> {
    let labels: Vec<&ComponentLabel> = components
        .iter()
        .map(|component| &component.label)
        .collect();
    for (index, component) in components.iter().enumerate() {
        if labels
            .iter()
            .take(index)
            .any(|seen| **seen == component.label)
        {
            return Err(input(
                format!("/components/{index}/label"),
                format!(
                    "component label {:?} is not unique in this contract",
                    component.label.0
                ),
            ));
        }
        let entries = component.requires.iter().flatten().enumerate();
        for (position, entry) in entries {
            if !labels.contains(&&entry.component) {
                return Err(input(
                    format!("/components/{index}/requires/{position}/component"),
                    format!(
                        "{:?} is not a component label in this contract; use the label, not the id",
                        entry.component.0
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// The `components` of a cycle rule or a layer rule name declared components.
pub(crate) fn check_rule_components(components: &[Component], rules: &[Rule]) -> Parsed<()> {
    for (index, rule) in rules.iter().enumerate() {
        let named = match rule {
            Rule::NoComponentCycles(rule) => rule.components.as_ref(),
            Rule::LayerOrder(rule) => rule.components.as_ref(),
            _ => None,
        };
        let unknown = named.into_iter().flatten().find(|label| {
            !components
                .iter()
                .any(|component| component.label == **label)
        });
        if let Some(label) = unknown {
            return Err(invalid(format!(
                "rules[{index}].components names no declared component: {:?}",
                label.0
            )));
        }
    }
    Ok(())
}

/// Each id of the contract is unique: components, the records of the declarations,
/// rules, and the entities and relationships of the UML Target.
fn check_unique_ids(
    components: &[Component],
    records: Option<&Declarations>,
    rules: &[Rule],
) -> Parsed<()> {
    let mut ids: Vec<&ItemId> = components.iter().map(|component| &component.id).collect();
    ids.extend(rule_declaration_ids(records, rules));
    if repeats(&ids) {
        return Err(invalid("duplicate contract ID"));
    }
    Ok(())
}

pub(crate) fn rule_declaration_ids<'a>(
    records: Option<&'a Declarations>,
    rules: &'a [Rule],
) -> Vec<&'a ItemId> {
    let mut ids = Vec::new();
    if let Some(records) = records {
        ids.extend(record_ids(records));
    }
    ids.extend(rules.iter().map(|rule| &head_of(rule).id));
    if let Some(target) = records.and_then(|records| records.uml.as_ref()) {
        ids.extend(target.entities.iter().map(|entity| &entity.id));
        ids.extend(target.relationships.iter().map(|edge| &edge.id));
    }
    ids
}

#[cfg(test)]
#[path = "contract_tests.rs"]
mod tests;
