// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Base-layer SQLite row projection for Verification, Discovery (without code index), and Target runs.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_store::{AccessConformanceRow, BaseTables};
use serde_json::{Map, Value};

pub(crate) mod call_rows;
mod coverage_rows;
mod finding_owners;
mod finding_rows;
mod graph_rows;
pub(crate) mod handover;
pub(crate) mod import_rows;
pub(crate) mod location_index;
pub(crate) mod metrics;
pub(crate) mod origin_sites;
pub(crate) mod relation_body;
pub(crate) mod relation_records;
pub(crate) mod relation_rows;
pub(crate) mod source_call_rows;
pub(crate) mod symbol_rows;
mod system_map;
mod target_rows;
mod verdict_rows;
mod verdict_views;
mod window_rows;

pub use target_rows::TargetStoreContext;

use crate::explorer::ExplorerPart;
use crate::location::Location;
use coverage_rows::{
    populate_collection_gaps, populate_coverage_parts, populate_sources_and_excluded,
    populate_windows_and_engineering,
};
use handover::{explorer_values, location_values};
use location_index::{extract_site_coords, opt_text, LocationIndex};
use metrics::array_objs;
use relation_rows::build_relations;
use system_map::populate_system_map_edges;
use target_rows::build_target_tables;
use verdict_rows::populate_verdict_and_findings;

/// Contract component metadata used to enrich Verification topology identically to Python `publish/target.py`.
#[derive(Clone, Debug)]
pub struct ContractComponentInfo {
    /// Declared component identifier.
    pub id: String,
    /// Contract-relative path (`""` for root).
    pub path: String,
    /// Parent component identifier if nested.
    pub parent: Option<String>,
    /// Display name (resolved from root contract document when `path == ""`).
    pub name: String,
}

/// Caller-supplied Verification context passed alongside `&EngineFrame` to [`prepare_base_store`].
#[derive(Clone, Debug, Default)]
pub struct BaseStoreContext {
    /// Assessed file digests (`path -> sha256_hex`) computed by `archkeel-runner`.
    pub file_digests: BTreeMap<String, String>,
    /// Contract documents keyed by contract node path (if resolved).
    pub contract_documents: Option<Map<String, Value>>,
    /// Contract component hierarchy for topology enrichment (`enrich_topology_from_contract`).
    pub contract_components: Vec<ContractComponentInfo>,
    /// Contract-revision digest matching `contract_documents`/`contract_components`.
    pub contract_revision: Option<String>,
}

/// Discovery (observed-only, `code_index = false`) context passed to [`prepare_discovery_base_store`].
#[derive(Clone, Debug, Default)]
pub struct DiscoveryStoreContext {
    /// Assessed file digests (`path -> sha256_hex`) computed by `archkeel-runner`.
    pub file_digests: BTreeMap<String, String>,
    /// Serialized `Discovered` scan frame object.
    pub frame: Map<String, Value>,
}

pub(crate) fn build_verification_tables(
    doc: &Map<String, Value>,
    context: &BaseStoreContext,
    explorer: &[ExplorerPart],
    locations: &BTreeMap<String, Location>,
) -> Result<BaseTables, String> {
    let records = explorer_values(explorer.iter().map(|part| (None, part)))?;
    let mut topology = build_verification_topology(doc, context, &records, locations)?;
    let holds = coverage_rows::take_target_holds(&mut topology).map_err(|e| e.to_string())?;
    let mut tables = BaseTables::default();
    let mut extra_site_digests: BTreeMap<String, String> = BTreeMap::new();
    let mut site_paths: Vec<(String, i64)> = Vec::new();

    populate_verdict_and_findings(
        doc,
        &topology,
        holds.as_ref(),
        &mut tables,
        &mut extra_site_digests,
        &mut site_paths,
    )?;
    populate_windows_and_engineering(doc, &records, &mut tables)?;
    if let Some(layers) = topology.get("layers").and_then(Value::as_array) {
        for (seq, layer) in layers.iter().enumerate() {
            let part = layer.get("part").and_then(Value::as_str).map(str::to_owned);
            let arr = layer
                .get("layers")
                .cloned()
                .unwrap_or(Value::Array(Vec::new()));
            tables
                .declared_layers
                .push(archkeel_store::DeclaredLayersRow {
                    seq: i64::try_from(seq).unwrap_or(i64::MAX),
                    part,
                    layers_json: location_index::compact_json(&arr)?,
                    body_json: Some(location_index::compact_json(layer)?),
                });
        }
    }
    populate_sources_and_excluded(doc, &context.file_digests, &mut tables);

    let mut index = LocationIndex::new(context.file_digests.clone());
    for (p, d) in &extra_site_digests {
        index.record_assessed_digest(p, d);
    }
    if let Some(holds) = holds {
        coverage_rows::populate_topology_target_holds(doc, &holds, &mut tables, &mut index)?;
    }
    if let Some(locs) = doc.get("locations").and_then(Value::as_object) {
        register_access_locations(&tables.access_conformance, locs, &mut index);
        if let Some(windows) = doc.get("windows").and_then(Value::as_object) {
            index.register_window_evidence(windows, locs);
        }
    }
    register_verification_cause_locations(doc, &mut index);
    for (path, line) in site_paths {
        index.register_location(&path, line, None, None);
    }

    topology.insert(
        "verdict".to_owned(),
        doc.get("status").cloned().unwrap_or(Value::Null),
    );
    topology.insert("observed_only".to_owned(), Value::Bool(false));

    let mut graph_ctx = graph_rows::build_elements(&topology, &mut index)?;
    let (relations, relation_evidence) =
        build_relations(&topology, explorer, locations, &mut graph_ctx, &mut index)?;
    let (source_file, location) = index.into_rows();

    tables.source_file = source_file;
    tables.location = location;
    tables.element = graph_ctx.elements;
    tables.relation = relations;
    tables.relation_evidence = relation_evidence;
    populate_system_map_edges(&mut tables)?;
    Ok(tables)
}

/// Project a Discovery (observed-only, `code_index = false`) scan frame into Base-layer SQLite rows.
pub fn prepare_discovery_base_store(
    context: DiscoveryStoreContext,
    explorer: &[ExplorerPart],
    locations: &BTreeMap<String, Location>,
) -> Result<BaseTables, String> {
    let mut doc = context.frame;
    let mut tables = BaseTables::default();
    verdict_rows::populate_limitations(&doc, &mut tables.limitation)?;
    populate_collection_gaps(&doc, &mut tables.collection_gap)?;
    let records = explorer_values(explorer.iter().map(|part| (None, part)))?;
    populate_coverage_parts(&doc, &records, &mut tables.coverage_part)?;

    let mut topology = Map::new();
    topology.insert("version".to_owned(), Value::Number(1u64.into()));
    for key in ["components", "modules", "edges"] {
        topology.insert(key.to_owned(), Value::Array(Vec::new()));
    }
    let connectors = doc
        .remove("connectors")
        .unwrap_or_else(|| Value::Array(Vec::new()));
    topology.insert("connectors".to_owned(), connectors);
    topology.insert("explorer".to_owned(), records);
    topology.insert(
        "locations".to_owned(),
        Value::Object(location_values(locations)),
    );
    for key in ["coverage", "collection_gaps", "file_sizes"] {
        if let Some(value) = doc.remove(key) {
            topology.insert(key.to_owned(), value);
        }
    }
    topology.insert("observed_only".to_owned(), Value::Bool(true));

    let mut index = LocationIndex::new(context.file_digests);
    let mut graph_ctx = graph_rows::build_elements(&topology, &mut index)?;
    let (relations, relation_evidence) =
        build_relations(&topology, explorer, locations, &mut graph_ctx, &mut index)?;
    let (source_file, location) = index.into_rows();

    tables.source_file = source_file;
    tables.location = location;
    tables.element = graph_ctx.elements;
    tables.relation = relations;
    tables.relation_evidence = relation_evidence;
    populate_system_map_edges(&mut tables)?;
    Ok(tables)
}

/// Project a Target (`contract_v2`) contract result into Base-layer SQLite rows.
pub fn prepare_target_store(context: &TargetStoreContext) -> Result<BaseTables, String> {
    build_target_tables(context)
}

fn build_verification_topology(
    doc: &Map<String, Value>,
    context: &BaseStoreContext,
    records: &Value,
    locations: &BTreeMap<String, Location>,
) -> Result<Map<String, Value>, String> {
    let mut topology = doc
        .get("topology")
        .and_then(Value::as_object)
        .cloned()
        .ok_or_else(|| "the core did not give Explorer topology".to_owned())?;

    topology.insert("explorer".to_owned(), records.clone());
    topology.insert(
        "locations".to_owned(),
        Value::Object(location_values(locations)),
    );
    for key in ["connectors", "file_sizes", "coverage", "contract_revision"] {
        if let Some(v) = doc.get(key) {
            topology.insert(key.to_owned(), v.clone());
        }
    }

    if let Some(sys) = doc.get("system").and_then(Value::as_object) {
        let part_rows = sys
            .get("parts")
            .and_then(Value::as_array)
            .ok_or_else(|| "the core frame has invalid system parts".to_owned())?;
        let raw_ifaces = sys
            .get("interfaces")
            .and_then(Value::as_array)
            .ok_or_else(|| "the core frame has invalid system interfaces".to_owned())?;
        let part_ids: BTreeSet<String> = part_rows
            .iter()
            .filter_map(|p| p.get("id").and_then(Value::as_str).map(str::to_owned))
            .collect();
        let ifaces: Vec<Value> = raw_ifaces
            .iter()
            .filter(|item| {
                let src = item.get("source").and_then(Value::as_str);
                let tgt = item.get("target").and_then(Value::as_str);
                src.is_some_and(|s| part_ids.contains(s))
                    && tgt.is_some_and(|t| part_ids.contains(t))
            })
            .cloned()
            .collect();
        topology.insert("system_parts".to_owned(), Value::Array(part_rows.clone()));
        topology.insert("interfaces".to_owned(), Value::Array(ifaces));
    }

    enrich_topology_from_contract(&mut topology, context);
    Ok(topology)
}

fn enrich_topology_from_contract(topology: &mut Map<String, Value>, context: &BaseStoreContext) {
    let topo_rev = topology.get("contract_revision").and_then(Value::as_str);
    if topo_rev.is_none() || topo_rev != context.contract_revision.as_deref() {
        return;
    }
    if let Some(docs) = &context.contract_documents {
        topology.insert("documents".to_owned(), Value::Object(docs.clone()));
    }
    let Some(comps_arr) = topology
        .get("components")
        .and_then(Value::as_array)
        .cloned()
    else {
        return;
    };
    let by_id: BTreeMap<&str, &ContractComponentInfo> = context
        .contract_components
        .iter()
        .map(|c| (c.id.as_str(), c))
        .collect();
    let part_by_id: BTreeMap<String, Option<String>> = comps_arr
        .iter()
        .filter_map(|c| {
            let obj = c.as_object()?;
            let id = obj.get("id")?.as_str()?.to_owned();
            Some((id, opt_text(obj.get("part"))))
        })
        .collect();
    let has_parts = topology
        .get("system_parts")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty());
    let root_comp = context
        .contract_components
        .iter()
        .find(|c| c.path.is_empty());

    let owned: BTreeSet<String> = array_objs(topology.get("modules"))
        .into_iter()
        .filter_map(|m| opt_text(m.get("component")))
        .collect();

    let unwrapped = compute_unwrapped_wrappers(
        has_parts,
        root_comp,
        &context.contract_components,
        &part_by_id,
        &owned,
    );

    let mut kept = Vec::with_capacity(comps_arr.len());
    for item in comps_arr {
        let Some(mut row) = item.as_object().cloned() else {
            kept.push(item);
            continue;
        };
        let Some(cid) = row.get("id").and_then(Value::as_str).map(str::to_owned) else {
            kept.push(Value::Object(row));
            continue;
        };
        if unwrapped.contains(&cid) {
            continue;
        }
        enrich_component_row(
            &mut row,
            by_id.get(cid.as_str()).copied(),
            has_parts,
            &part_by_id,
            &unwrapped,
        );
        kept.push(Value::Object(row));
    }
    topology.insert("components".to_owned(), Value::Array(kept));
}

fn compute_unwrapped_wrappers(
    has_parts: bool,
    root_comp: Option<&ContractComponentInfo>,
    contract_components: &[ContractComponentInfo],
    part_by_id: &BTreeMap<String, Option<String>>,
    owned: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut unwrapped = BTreeSet::new();
    let Some(rc) = root_comp.filter(|_| !has_parts) else {
        return unwrapped;
    };
    let mut cursor: Option<String> = Some(rc.id.clone());
    while let Some(cur) = cursor {
        if !part_by_id.contains_key(&cur) || owned.contains(&cur) {
            break;
        }
        let children: Vec<String> = contract_components
            .iter()
            .filter(|c| c.parent.as_deref() == Some(cur.as_str()) && part_by_id.contains_key(&c.id))
            .map(|c| c.id.clone())
            .collect();
        if children.is_empty() {
            break;
        }
        unwrapped.insert(cur);
        cursor = (children.len() == 1).then(|| children[0].clone());
    }
    unwrapped
}

fn enrich_component_row(
    row: &mut Map<String, Value>,
    decl_opt: Option<&ContractComponentInfo>,
    has_parts: bool,
    part_by_id: &BTreeMap<String, Option<String>>,
    unwrapped: &BTreeSet<String>,
) {
    let Some(decl) = decl_opt else {
        return;
    };
    if !row.contains_key("path") {
        row.insert("path".to_owned(), Value::String(decl.path.clone()));
    }
    if decl.path.is_empty() {
        row.insert("name".to_owned(), Value::String(decl.name.clone()));
    }
    if !row.get("parent").is_none_or(Value::is_null) {
        return;
    }
    let Some(parent) = &decl.parent else {
        return;
    };
    if !part_by_id.contains_key(parent) || unwrapped.contains(parent) {
        return;
    }
    let same_part = !has_parts
        || part_by_id.get(parent).and_then(Option::as_deref)
            == row.get("part").and_then(Value::as_str);
    if same_part {
        row.insert("parent".to_owned(), Value::String(parent.clone()));
    }
}

fn register_verification_cause_locations(doc: &Map<String, Value>, index: &mut LocationIndex) {
    let Some(verif) = doc.get("verification").and_then(Value::as_object) else {
        return;
    };
    let items = ["access_causes", "gaps"]
        .into_iter()
        .filter_map(|key| verif.get(key)?.as_array())
        .flatten();
    for item in items {
        for loc in item
            .get("locations")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some((path, line, end_line, col)) = extract_site_coords(Some(loc)) {
                index.register_location(&path, line, end_line, col);
            }
        }
    }
}

fn register_access_locations(
    rows: &[AccessConformanceRow],
    locs: &Map<String, Value>,
    index: &mut LocationIndex,
) {
    for ac in rows {
        let Ok(obj) = serde_json::from_str::<Value>(&ac.evidence_json) else {
            continue;
        };
        for ev in obj
            .get("evidence")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if let Some((path, line, end_line, col)) = extract_site_coords(locs.get(ev)) {
                index.register_location(&path, line, end_line, col);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use origin_sites::resolve_origin_sites;

    #[test]
    fn access_locations_preserve_end_line_and_col_before_site_paths() {
        let mut index = LocationIndex::new(BTreeMap::new());
        let locs: Map<String, Value> = serde_json::from_value(serde_json::json!({
            "L1": { "path": "src/a.py", "line": 12, "end_line": 14, "column": 5 }
        }))
        .expect("locs");
        let ac = vec![AccessConformanceRow {
            id: 0,
            rule: "R".to_owned(),
            source_component: "c1".to_owned(),
            target_component: "c2".to_owned(),
            verdict: "covered".to_owned(),
            fact_id: None,
            observed_binding: None,
            contract_declaration: None,
            granted_operation: None,
            reason: None,
            evidence_json: r#"{"evidence":["L1"]}"#.to_owned(),
        }];
        register_access_locations(&ac, &locs, &mut index);
        index.register_location("src/a.py", 12, None, None);
        let (_, rows) = index.into_rows();
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].end_line, rows[0].col), (Some(14), Some(5)));
    }

    #[test]
    fn origin_sites_skip_empty_evidence_ids_and_resolve_valid_ones() {
        let locs: Map<String, Value> = serde_json::from_value(serde_json::json!({
            "EV1": { "path": "src/b.py", "line": 9, "end_line": 9, "column": 1 }
        }))
        .expect("locs");
        let row: Map<String, Value> = serde_json::from_value(serde_json::json!({
            "origin_facts_complete": true,
            "origin_facts": [{ "id": "F1", "evidence_ids": ["", "EV1"] }]
        }))
        .expect("row");
        let (sites, incomplete) = resolve_origin_sites(&row, Vec::new(), &locs, None);
        assert!(incomplete);
        assert_eq!(sites.len(), 1);
        assert_eq!(sites[0].evidence_id.as_deref(), Some("EV1"));
    }
}
