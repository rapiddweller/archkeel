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
    fn field_fixture() -> (Value, Value, Value) {
        (
            serde_json::json!({
                "module": "m",
                "module_file": {"kind": "observed", "id": "FILE-1"},
                "evidence_ids": ["class"],
                "attributes": [{"definition_id": "F", "name": "x", "evidence_ids": ["field"]}]
            }),
            serde_json::json!([{"id": "FILE-1", "module": "m", "path": "m.py"}]),
            serde_json::json!({
                "class": {"path": "m.py", "line": 1},
                "field": {"path": "m.py", "line": 2},
                "other": {"path": "m.py", "line": 3},
                "foreign": {"path": "other.py", "line": 1}
            }),
        )
    }

    fn enrich_test_fields(body: &Value, files: &Value, locations: &Value, count: usize) -> Value {
        let mut candidate = body.as_object().expect("body").clone();
        let file_rows = files
            .as_array()
            .expect("files")
            .iter()
            .map(|file| file.as_object().expect("file"))
            .collect::<Vec<_>>();
        let mut index = LocationIndex::new(BTreeMap::new());
        enrich_attribute_evidence(
            &mut candidate,
            &file_rows,
            locations.as_object(),
            &BTreeMap::from([("F".to_owned(), count)]),
            &mut index,
        );
        Value::Object(candidate)
    }

    #[test]
    fn field_evidence_requires_one_local_site_and_one_observed_owner_file() {
        let (body, files, locations) = field_fixture();
        let enriched = enrich_test_fields(&body, &files, &locations, 1);
        assert_eq!(
            enriched["attributes"][0]["declaration_evidence"],
            serde_json::json!([{
                "path": "m.py", "line": 2, "evidence_id": "field",
                "reference": super::super::location_index::location_reference("m.py", 2)
            }])
        );

        for evidence_ids in [
            serde_json::json!(["missing"]),
            serde_json::json!(["foreign"]),
            serde_json::json!(["field", "other"]),
        ] {
            let mut field = body.clone();
            field["attributes"][0]["evidence_ids"] = evidence_ids;
            assert_eq!(enrich_test_fields(&field, &files, &locations, 1), field);
        }
        assert_eq!(enrich_test_fields(&body, &files, &locations, 2), body);
        let duplicate_files = serde_json::json!([files[0].clone(), files[0].clone()]);
        assert_eq!(
            enrich_test_fields(&body, &duplicate_files, &locations, 1),
            body
        );
        let mut wrong_module = files.clone();
        wrong_module[0]["module"] = serde_json::json!("other");
        assert_eq!(
            enrich_test_fields(&body, &wrong_module, &locations, 1),
            body
        );
        let mut ambiguous_owner = body.clone();
        ambiguous_owner["module_file"] = serde_json::json!({"kind": "ambiguous"});
        assert_eq!(
            enrich_test_fields(&ambiguous_owner, &files, &locations, 1),
            ambiguous_owner
        );
        assert_eq!(
            enrich_test_fields(&body, &files, &serde_json::json!({}), 1),
            body
        );
        for class_ids in [
            serde_json::json!(["class", "other"]),
            serde_json::json!(["absent"]),
        ] {
            let mut no_class_site = body.clone();
            no_class_site["evidence_ids"] = class_ids;
            assert_eq!(
                enrich_test_fields(&no_class_site, &files, &locations, 1),
                no_class_site
            );
        }
    }

    #[test]
    fn field_evidence_rejects_invalid_coordinates_and_file_ids() {
        let (body, files, locations) = field_fixture();
        for line in [
            Value::Null,
            serde_json::json!(0),
            serde_json::json!(-1),
            serde_json::json!(true),
            serde_json::json!(false),
            serde_json::json!("1"),
            serde_json::json!(1.5),
            serde_json::json!(1_i64 << 31),
        ] {
            let mut invalid = locations.clone();
            invalid["field"]["line"] = line;
            assert_eq!(enrich_test_fields(&body, &files, &invalid, 1), body);
        }
        let mut missing = locations.clone();
        missing["field"]
            .as_object_mut()
            .expect("site")
            .remove("line");
        assert_eq!(enrich_test_fields(&body, &files, &missing, 1), body);

        for id in [Value::Null, serde_json::json!(""), serde_json::json!("  ")] {
            let mut owner = body.clone();
            let mut observed = files.clone();
            owner["module_file"]["id"] = id.clone();
            observed[0]["id"] = id;
            assert_eq!(enrich_test_fields(&owner, &observed, &locations, 1), owner);
        }
        let mut owner = body.clone();
        let mut observed = files.clone();
        owner["module_file"]
            .as_object_mut()
            .expect("owner")
            .remove("id");
        observed[0].as_object_mut().expect("file").remove("id");
        assert_eq!(enrich_test_fields(&owner, &observed, &locations, 1), owner);
    }
}
