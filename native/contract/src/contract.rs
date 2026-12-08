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
use crate::rules::{check_rule_features, parse_rule, rule_kind};
use crate::version::ContractVersion;

#[cfg(feature = "test-parse-count")]
thread_local! {
    static PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The number of contract tree assemblies on this test thread.
#[cfg(feature = "test-parse-count")]
pub fn parse_count() -> usize {
    PARSES.get()
}

/// Count one tree assembly (the test counter of the work that a scan does).
#[cfg(feature = "test-parse-count")]
pub(crate) fn count_assembly() {
    PARSES.with(|count| count.set(count.get() + 1));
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

/// The `components` of a cycle rule or a layer rule name declared components.
pub(crate) fn check_rule_components(components: &[Component], rules: &[Rule]) -> Parsed<()> {
    for (index, rule) in rules.iter().enumerate() {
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

/// The rules and the declarations of a flat-shaped test document, read as the root node of a marker-6 tree:
/// the grammar tests of the rules and the declarations go through the one node reader.
#[cfg(test)]
pub(crate) fn parse_file(
    bytes: &[u8],
) -> Result<crate::document::Contract, crate::error::ParseError> {
    use crate::error::{ErrorKind, ParseError};
    let flat: serde_json::Value = serde_json::from_slice(bytes).map_err(|error| ParseError {
        kind: ErrorKind::Invalid,
        message: error.to_string(),
    })?;
    let mut root = serde_json::json!({
        "schema": crate::node6_parse::NODE6_SCHEMA, "id": "shop", "responsibilities": ["Own."],
    });
    for key in ["rules", "declarations"] {
        if let Some(value) = flat.get(key) {
            root[key] = value.clone();
        }
    }
    let nodes = std::collections::BTreeMap::from([(
        ".archkeel.json".to_owned(),
        root.to_string().into_bytes(),
    )]);
    struct One(std::collections::BTreeMap<String, Vec<u8>>);
    impl crate::policy::TreeReader for One {
        fn read(&self, path: &str) -> Result<Option<Vec<u8>>, crate::policy::ReadFailure> {
            Ok(self.0.get(path).cloned())
        }
        fn child_dirs(&self, _: &str) -> Result<Vec<String>, crate::policy::ReadFailure> {
            Ok(Vec::new())
        }
    }
    crate::policy::assemble_directory_tree(&One(nodes))
        .map(|tree| tree.flat_contract())
        .map_err(|error| ParseError {
            kind: ErrorKind::Invalid,
            message: error.to_string(),
        })
}
