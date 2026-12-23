// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Target-mode Base store projection (`contract_revision`, `declared_*`, and declared topology).

use std::collections::BTreeMap;

use archkeel_store::{
    BaseTables, ContractRevisionRow, DeclaredDocumentRow, DeclaredLayersRow, IndexedJsonRow,
};
use serde_json::{Map, Value};

use super::graph_rows::build_elements;
use super::location_index::{compact_json, LocationIndex};
use super::relation_rows::build_relations;
use super::system_map::populate_system_map_edges;

/// Contract-only Target snapshot input passed from `archkeel-core` to [`super::prepare_target_store`].
#[derive(Clone, Debug)]
pub struct TargetStoreContext {
    /// Contract tree revision digest.
    pub revision_digest: String,
    /// Map of contract file paths to SHA-256 digests.
    pub revision_files: BTreeMap<String, String>,
    /// Canonical repository root path string.
    pub canonical_root: String,
    /// Declared components matching `publish/target.py`.
    pub components: Vec<Value>,
    /// Declared `requires` entries matching `publish/target.py`.
    pub requires: Vec<Value>,
    /// Declared `layers` rules matching `publish/target.py`.
    pub layers: Vec<Value>,
    /// Declared rule summaries matching `publish/target.py`.
    pub rules: Vec<Value>,
    /// Declared premises / window patterns summary if present.
    pub declarations: Option<Value>,
    /// Contract documents keyed by contract file path.
    pub documents: Option<Map<String, Value>>,
    /// Contract holds if any.
    pub holds: Vec<Value>,
}

pub(crate) fn build_target_tables(ctx: &TargetStoreContext) -> Result<BaseTables, String> {
    let mut tables = BaseTables {
        contract_revision: Some(ContractRevisionRow {
            digest: ctx.revision_digest.clone(),
            files_json: compact_json(&ctx.revision_files)?,
            rules_json: compact_json(&ctx.rules)?,
            declarations_json: Some(compact_json(&ctx.declarations)?),
        }),
        ..BaseTables::default()
    };

    for (seq, layer) in ctx.layers.iter().enumerate() {
        let part = layer.get("part").and_then(Value::as_str).map(str::to_owned);
        let layers_arr = layer
            .get("layers")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        tables.declared_layers.push(DeclaredLayersRow {
            seq: i64::try_from(seq).unwrap_or(i64::MAX),
            part,
            layers_json: compact_json(&layers_arr)?,
            body_json: Some(compact_json(layer)?),
        });
    }

    let uml = ctx
        .documents
        .as_ref()
        .and_then(|docs| docs.get(".archkeel.json"))
        .and_then(|root| root.get("declarations"))
        .and_then(|decl| decl.get("uml"))
        .cloned()
        .unwrap_or(Value::Null);
    tables.declared_uml.push(IndexedJsonRow {
        seq: 0,
        body_json: compact_json(&uml)?,
    });

    let mut comp_paths: BTreeMap<String, String> = BTreeMap::new();
    if let Some(docs) = &ctx.documents {
        for (path, node) in docs {
            let cid = node.get("id").and_then(Value::as_str).map(str::to_owned);
            if let Some(id) = &cid {
                comp_paths.insert(id.clone(), path.clone());
            }
            tables.declared_document.push(DeclaredDocumentRow {
                path: path.clone(),
                component_id: cid,
                body_json: compact_json(node)?,
            });
        }
    }

    for (seq, hold) in ctx.holds.iter().enumerate() {
        tables.declared_hold.push(IndexedJsonRow {
            seq: i64::try_from(seq).unwrap_or(i64::MAX),
            body_json: compact_json(hold)?,
        });
    }

    let mut components = Vec::with_capacity(ctx.components.len());
    for comp in &ctx.components {
        let mut obj = comp.as_object().cloned().unwrap_or_default();
        if let Some(cid) = obj.get("id").and_then(Value::as_str) {
            if let Some(cpath) = comp_paths.get(cid) {
                obj.insert("contract_path".to_owned(), Value::String(cpath.clone()));
            }
        }
        components.push(Value::Object(obj));
    }

    let mut requires = Vec::with_capacity(ctx.requires.len());
    for req in &ctx.requires {
        let mut obj = req.as_object().cloned().unwrap_or_default();
        obj.insert("origin".to_owned(), Value::String("declared".to_owned()));
        requires.push(Value::Object(obj));
    }

    let mut topology = Map::new();
    topology.insert("version".to_owned(), Value::Number(1u64.into()));
    topology.insert("components".to_owned(), Value::Array(components));
    topology.insert(
        "documents".to_owned(),
        ctx.documents
            .clone()
            .map_or_else(|| Value::Object(Map::new()), Value::Object),
    );
    topology.insert("modules".to_owned(), Value::Array(Vec::new()));
    topology.insert("edges".to_owned(), Value::Array(Vec::new()));
    topology.insert("requires".to_owned(), Value::Array(requires));

    let mut index = LocationIndex::new(BTreeMap::new());
    let mut graph_ctx = build_elements(&topology, &mut index)?;
    let (relations, relation_evidence) = build_relations(
        &topology,
        &[],
        &Default::default(),
        &mut graph_ctx,
        &mut index,
    )?;
    let (source_file, location) = index.into_rows();

    tables.source_file = source_file;
    tables.location = location;
    tables.element = graph_ctx.elements;
    tables.relation = relations;
    tables.relation_evidence = relation_evidence;
    populate_system_map_edges(&mut tables)?;
    Ok(tables)
}
