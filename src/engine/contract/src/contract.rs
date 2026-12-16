// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The rule list of a contract: the kinds and the feature gates run before the rule bodies, and the rules and
//! the declarations are checked against the components (the node reader of marker 6 calls these).

use crate::declarations::record_ids;
use crate::error::{invalid, Parsed};
use crate::json::Json;
use crate::model::{Component, ItemId};
use crate::model_declarations::Declarations;
use crate::rule::{head_of, rule_components, Rule};
use crate::rules::{parse_rule, rule_kind};

#[cfg(feature = "test-parse-count")]
static PARSES: std::sync::Mutex<Vec<(std::thread::ThreadId, usize)>> =
    std::sync::Mutex::new(Vec::new());

/// The number of contract tree assemblies on this test thread.
#[cfg(feature = "test-parse-count")]
pub(crate) fn parse_count() -> usize {
    let tid = std::thread::current().id();
    let guard = match PARSES.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    for (owner, count) in guard.iter() {
        if *owner == tid {
            return *count;
        }
    }
    0
}

/// Count one tree assembly (the test counter of the work that a scan does).
#[cfg(feature = "test-parse-count")]
pub(crate) fn count_assembly() {
    let tid = std::thread::current().id();
    let mut guard = match PARSES.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    for (owner, count) in guard.iter_mut() {
        if *owner == tid {
            *count += 1;
            return;
        }
    }
    guard.push((tid, 1));
}

/// Check the rule kinds before parsing the rule bodies.
pub(crate) fn parse_rules(rules_raw: &[Json]) -> Parsed<Vec<Rule>> {
    let kinds = rules_raw
        .iter()
        .enumerate()
        .map(|(index, value)| rule_kind(value, &format!("rules[{index}]")))
        .collect::<Parsed<Vec<_>>>()?;
    rules_raw
        .iter()
        .zip(&kinds)
        .enumerate()
        .map(|(index, (value, kind))| parse_rule(value, &format!("rules[{index}]"), *kind))
        .collect()
}

/// The `components` of a cycle rule or a layer rule name declared components.
pub(crate) fn check_rule_components(components: &[Component], rules: &[Rule]) -> Parsed<()> {
    for (index, rule) in rules.iter().enumerate() {
        if let Rule::Limit(spec) = rule {
            let mut ids = spec
                .applications()
                .iter()
                .filter_map(|limit| match limit.scope() {
                    crate::limit::LimitScope::Component(id) => Some(id.as_str()),
                    crate::limit::LimitScope::Module(_) => None,
                });
            if let Some(id) = ids.find(|id| !components.iter().any(|c| c.label.as_text() == *id)) {
                return Err(invalid(format!(
                    "rules[{index}] names no declared component: {id}"
                )));
            }
        }
        let unknown = rule_components(rule).into_iter().flatten().find(|label| {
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

/// The contract of the rules and the declarations of a test document, read as the root node of a tree.
#[cfg(test)]
pub(crate) fn read_rules_and_declarations(
    bytes: &[u8],
) -> Result<crate::document::Contract, crate::error::ParseError> {
    let invalid = |message: String| crate::error::ParseError {
        kind: crate::error::ErrorKind::Invalid,
        message,
    };
    let document = serde_json::from_slice(bytes).map_err(|error| invalid(error.to_string()))?;
    let root = crate::testing::root_node_of_rules_and_declarations(&document);
    crate::testing::tree(&[("", root)])
        .map(|tree| tree.comparison().clone())
        .map_err(|error| invalid(error.to_string()))
}
