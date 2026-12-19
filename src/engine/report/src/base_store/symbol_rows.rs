// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Symbol element projection (`definition`) and attribute declaration evidence.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::location_index::{
    array_objs, extract_site_coords, opt_text, record_key, text_or, LocationIndex,
};
use super::metrics::{push_element, resolve_module_endpoint, BuiltGraphContext};

pub(crate) fn build_symbols(
    topology: &Map<String, Value>,
    explorer: &[&Map<String, Value>],
    index: &mut LocationIndex,
    ctx: &mut BuiltGraphContext,
) -> Result<(), String> {
    let locations = topology.get("locations").and_then(Value::as_object);

    for part in explorer {
        let scope = opt_text(part.get("part"));
        let symbols = array_objs(part.get("symbols"));
        let files = array_objs(part.get("files"));
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for fid in attr_definition_ids(&symbols) {
            *counts.entry(fid).or_insert(0) += 1;
        }
        for sym in &symbols {
            let Some(qname) = sym.get("qualified_name").and_then(Value::as_str) else {
                continue;
            };
            let Some(module_name) = sym
                .get("module")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let sym_id = text_or(sym.get("id"), "");
            let key = record_key("definition", &sym_id, scope.as_deref())?;
            let owner = resolve_symbol_owner(sym, module_name, scope.as_deref(), ctx)?;
            let (source_loc_id, anchor_ref, declaration_evidence) =
                collect_symbol_anchor(sym, locations, index);

            let mut body = (*sym).clone();
            body.insert("fact_id".to_owned(), Value::String(sym_id));
            if let Some(short) = qname.rsplit('.').next() {
                body.insert("display_name".to_owned(), Value::String(short.to_owned()));
            }
            enrich_attribute_evidence(&mut body, &files, locations, &counts, index);
            if let Some(r) = anchor_ref {
                body.insert("source".to_owned(), Value::String(r));
            }
            if let Some(lang) = part.get("language") {
                body.insert("language".to_owned(), lang.clone());
            }
            if let Some(p) = &scope {
                body.insert("part".to_owned(), Value::String(p.clone()));
            }
            // Locations share a row per line. Each declaration keeps its own span.
            if !declaration_evidence.is_empty() {
                body.insert(
                    "declaration_evidence".to_owned(),
                    Value::Array(declaration_evidence),
                );
            }

            let kind = text_or(sym.get("kind"), "");
            push_element(
                ctx,
                &key,
                qname,
                &kind,
                owner.as_deref().unwrap_or("system"),
                source_loc_id,
                body,
            )?;
        }
    }
    Ok(())
}

pub(crate) fn resolve_symbol_owner(
    sym: &Map<String, Value>,
    module_name: &str,
    scope: Option<&str>,
    ctx: &BuiltGraphContext,
) -> Result<Option<String>, String> {
    if let Some(parent) = sym
        .get("lexical_parent_id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        return Ok(Some(record_key("definition", parent, scope)?));
    }
    resolve_module_endpoint(
        module_name,
        scope,
        sym.get("module_file"),
        &ctx.module_fact_ids,
    )
}

fn enrich_attribute_evidence(
    body: &mut Map<String, Value>,
    files: &[&Map<String, Value>],
    locations: Option<&Map<String, Value>>,
    counts: &BTreeMap<String, usize>,
    index: &mut LocationIndex,
) {
    let Some(path_owned) = verified_owner_file(body, files, locations) else {
        return;
    };
    let Some(attrs) = body.get_mut("attributes").and_then(Value::as_array_mut) else {
        return;
    };
    for attr in attrs.iter_mut().filter_map(Value::as_object_mut) {
        let Some(fact) = attr
            .get("definition_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        if counts.get(fact) != Some(&1) {
            continue;
        }
        let Some(ids) = attr
            .get("evidence_ids")
            .and_then(Value::as_array)
            .filter(|v| v.len() == 1)
        else {
            continue;
        };
        let Some(eid) = ids[0].as_str() else {
            continue;
        };
        let Some(site_val) = locations.and_then(|m| m.get(eid)) else {
            continue;
        };
        if let Some((spath, line, end_line, col)) = extract_site_coords(Some(site_val)) {
            if spath == path_owned && line <= i64::from(i32::MAX) {
                let (_, ref_id) = index.register_location(&spath, line, end_line, col);
                let mut decl_site = site_val.as_object().cloned().unwrap_or_default();
                decl_site.insert("evidence_id".to_owned(), Value::String(eid.to_owned()));
                decl_site.insert("reference".to_owned(), Value::String(ref_id));
                attr.insert(
                    "declaration_evidence".to_owned(),
                    Value::Array(vec![Value::Object(decl_site)]),
                );
            }
        }
    }
}

fn verified_owner_file(
    body: &Map<String, Value>,
    files: &[&Map<String, Value>],
    locations: Option<&Map<String, Value>>,
) -> Option<String> {
    let owner = body.get("module_file")?.as_object()?;
    if owner.get("kind")?.as_str() != Some("observed") {
        return None;
    }
    let file_id = owner.get("id")?.as_str().filter(|s| !s.trim().is_empty())?;
    let matches: Vec<_> = files
        .iter()
        .filter(|f| f.get("id").and_then(Value::as_str) == Some(file_id))
        .collect();
    if matches.len() != 1 || matches[0].get("module") != body.get("module") {
        return None;
    }
    let path = matches[0].get("path")?.as_str().filter(|s| !s.is_empty())?;
    let class_ids = body.get("evidence_ids")?.as_array()?;
    if class_ids.len() != 1 {
        return None;
    }
    let cid = class_ids[0].as_str()?;
    let class_site = locations?.get(cid)?.as_object()?;
    (class_site.get("path")?.as_str() == Some(path)).then(|| path.to_owned())
}

fn attr_definition_ids(symbols: &[&Map<String, Value>]) -> Vec<String> {
    let mut ids = Vec::new();
    for s in symbols {
        if let Some(fid) = s.get("id").and_then(Value::as_str) {
            ids.push(fid.to_owned());
        }
        for attr in array_objs(s.get("attributes")) {
            if let Some(fid) = attr.get("definition_id").and_then(Value::as_str) {
                ids.push(fid.to_owned());
            }
        }
    }
    ids
}

pub(crate) fn collect_symbol_anchor(
    sym: &Map<String, Value>,
    locations: Option<&Map<String, Value>>,
    index: &mut LocationIndex,
) -> (Option<i64>, Option<String>, Vec<Value>) {
    let Some(ev_ids) = sym.get("evidence_ids").and_then(Value::as_array) else {
        return (None, None, Vec::new());
    };
    let mut source_loc_id = None;
    let mut anchor_ref = None;
    let mut evidence = Vec::new();
    for ev in ev_ids.iter().filter_map(Value::as_str) {
        let Some(site_val) = locations.and_then(|m| m.get(ev)) else {
            continue;
        };
        let Some((path, line, end_line, col)) = extract_site_coords(Some(site_val)) else {
            continue;
        };
        let (loc_id, ref_id) = index.register_location(&path, line, end_line, col);
        if source_loc_id.is_none() {
            source_loc_id = Some(loc_id);
            anchor_ref = Some(ref_id.clone());
        }
        let mut decl_site = site_val.as_object().cloned().unwrap_or_default();
        decl_site.insert("evidence_id".to_owned(), Value::String(ev.to_owned()));
        decl_site.insert("reference".to_owned(), Value::String(ref_id));
        evidence.push(Value::Object(decl_site));
    }
    (source_loc_id, anchor_ref, evidence)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbol_anchor_keeps_multi_site_declaration_evidence_in_body() {
        let mut index = LocationIndex::new(BTreeMap::new());
        let locs: Map<String, Value> = serde_json::from_value(serde_json::json!({
            "E1": { "path": "src/a.py", "line": 3 },
            "E2": { "path": "src/a.py", "line": 10 }
        }))
        .expect("locs");
        let explorer_val = serde_json::json!([{
            "part": "core",
            "language": "python",
            "files": [],
            "symbols": [
                { "id": "S1", "kind": "function", "qualified_name": "a.single", "module": "a", "evidence_ids": ["E1"] },
                { "id": "S2", "kind": "function", "qualified_name": "a.multi", "module": "a", "evidence_ids": ["E1", "E2"] }
            ]
        }]);
        let topo: Map<String, Value> =
            serde_json::from_value(serde_json::json!({ "locations": locs })).expect("topo");
        let exp_arr = explorer_val.as_array().expect("arr");
        let exp: Vec<&Map<String, Value>> = exp_arr.iter().filter_map(Value::as_object).collect();
        let mut ctx = BuiltGraphContext {
            elements: Vec::new(),
            elem_meta: BTreeMap::new(),
            elem_index_by_id_path: BTreeMap::new(),
            module_fact_ids: BTreeMap::from([(
                record_key("module", "a", Some("core")).expect("k"),
                None,
            )]),
        };
        build_symbols(&topo, &exp, &mut index, &mut ctx).expect("symbols");
        assert_eq!(ctx.elements.len(), 2);
        let b0: Value = serde_json::from_str(&ctx.elements[0].body).expect("b0");
        let b1: Value = serde_json::from_str(&ctx.elements[1].body).expect("b1");
        assert_eq!(b0["declaration_evidence"][0]["evidence_id"], "E1");
        assert_eq!(b0["evidence_ids"][0], "E1");
        assert_eq!(b1["declaration_evidence"].as_array().map(Vec::len), Some(2));
    }
}
