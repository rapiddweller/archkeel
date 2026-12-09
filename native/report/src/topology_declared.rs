// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The declared structure of the contract tree as display rows (AD-594): each `requires` entry
//! with the number of observed imports that use it, and the layers of each `layer_order` rule.
//! It makes no decision: the rules decide, and these rows only show what the contract states.

use std::collections::BTreeMap;

use archkeel_contract::{head_of, Rule};
use archkeel_model::{Model, ModelTree};
use schemars::JsonSchema;
use serde::Serialize;

/// What a `requires` entry states besides its two components.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Declared {
    pub(crate) rationale: String,
    pub(crate) through: Vec<String>,
    pub(crate) granted_operations: Vec<String>,
    pub(crate) type_bindings: Vec<String>,
    pub(crate) contract_digest: String,
}

/// One `requires` entry: the two components by id, and the observed imports that use it.
#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub(crate) struct Require {
    pub(crate) source: String,
    pub(crate) target: String,
    pub(crate) contract_digest: String,
    /// Zero says that no observed import uses the permission.
    pub(crate) imports: usize,
    /// Why the contract allows the pair.
    pub(crate) rationale: String,
    /// The explicitly granted selectors that an import of the pair must pass through; empty when the entry names none.
    pub(crate) through: Vec<String>,
    /// The declared `interface.operation` names from `grant.through`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) granted_operations: Vec<String>,
    /// The auto-granted provider type and constant bindings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) type_bindings: Vec<String>,
}

/// The layers of one `layer_order` rule, from the inner layer to the outer layer.
#[derive(Serialize, JsonSchema)]
pub(crate) struct LayerOrder {
    rule: String,
    contract_digest: String,
    layers: Vec<String>,
    /// The component id of the owning system part, absent for a single project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) part: Option<String>,
}

/// Each declared pair of the tree, by component id, with its rationale and its ports. A label is
/// local to its contract.
pub(crate) fn pairs(models: &ModelTree) -> BTreeMap<(String, String), Declared> {
    let mut pairs = BTreeMap::new();
    for model in models.models() {
        for component in Model::component_rows(model) {
            let targets = component.requires().iter().flatten().filter_map(|entry| {
                let id = model.component(entry.component().as_text())?;
                Some((Model::component_by_id(model, id)?, entry))
            });
            pairs.extend(targets.map(|(target, entry)| {
                let declared = Declared {
                    rationale: entry.rationale().clone(),
                    contract_digest: model.contract().digest().as_text().to_owned(),
                    through: entry
                        .through()
                        .iter()
                        .map(|s| s.as_text().to_owned())
                        .collect(),
                    granted_operations: entry.granted_operations().clone(),
                    type_bindings: entry.type_bindings().clone(),
                };
                let key = (
                    component.id().as_text().to_owned(),
                    target.id().as_text().to_owned(),
                );
                (key, declared)
            }));
        }
    }
    pairs
}

/// The declared pairs with the observed counts from the model.
pub(crate) fn requires(
    pairs: BTreeMap<(String, String), Declared>,
    counts: &BTreeMap<(&str, &str), usize>,
) -> Vec<Require> {
    pairs
        .into_iter()
        .map(|((source, target), declared)| Require {
            imports: counts
                .get(&(source.as_str(), target.as_str()))
                .copied()
                .unwrap_or(0),
            source,
            target,
            contract_digest: declared.contract_digest,
            rationale: declared.rationale,
            through: declared.through,
            granted_operations: declared.granted_operations,
            type_bindings: declared.type_bindings,
        })
        .collect()
}

/// The layers of each `layer_order` rule of the tree, in contract order.
pub(crate) fn layers(models: &ModelTree) -> Vec<LayerOrder> {
    models
        .models()
        .flat_map(|model| {
            model
                .contract()
                .rules()
                .iter()
                .map(move |rule| (model, rule))
        })
        .filter_map(|(model, rule)| match rule {
            Rule::LayerOrder(order) => Some(LayerOrder {
                rule: head_of(rule).id().as_text().to_owned(),
                contract_digest: model.contract().digest().as_text().to_owned(),
                layers: order.layers().clone(),
                part: None,
            }),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
#[path = "topology_declared_tests.rs"]
mod tests;
