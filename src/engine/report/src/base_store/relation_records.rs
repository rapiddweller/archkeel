// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Record expanders producing pre-normalized `call`, `connector`, `source_call`, and `import_site` rows.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_store::RelationKind;
use serde_json::{Map, Value};

use super::location_index::{array_objs, extract_site_coords, opt_text, record_key, text_or};
use super::metrics::{metric_hint, resolve_module_endpoint, BuiltGraphContext};
use super::origin_sites::{resolve_origin_sites, EvidenceSite};

pub(crate) fn build_call_rows(
    topology: &Map<String, Value>,
    ctx: &BuiltGraphContext,
    locations: &Map<String, Value>,
) -> Result<Vec<Map<String, Value>>, String> {
    let mut rows = Vec::new();
    for part_obj in array_objs(topology.get("explorer")) {
        let scope = opt_text(part_obj.get("part"));
        for data in array_objs(part_obj.get("calls")) {
            let origin = match opt_text(data.get("source_definition_id")).filter(|s| !s.is_empty())
            {
                Some(def_id) => Some(record_key("definition", &def_id, scope.as_deref())?),
                None => resolve_module_endpoint(
                    &text_or(data.get("source_module"), ""),
                    scope.as_deref(),
                    data.get("source_file"),
                    &ctx.module_fact_ids,
                )?,
            };
            let target = opt_text(data.get("target_definition_id"))
                .filter(|s| !s.is_empty())
                .map(|def_id| record_key("definition", &def_id, scope.as_deref()))
                .transpose()?;
            let status = text_or(data.get("status"), "");
            let resolution = if target.is_none() && status == "resolved" {
                "unresolved".to_owned()
            } else {
                status
            };
            let evidence = fact_locations(data, locations);
            let mut row = (*data).clone();
            row.insert(
                "fact_id".to_owned(),
                data.get("id").cloned().unwrap_or(Value::Null),
            );
            row.insert(
                "part".to_owned(),
                scope.clone().map_or(Value::Null, Value::String),
            );
            row.insert(
                "source".to_owned(),
                origin.map_or(Value::Null, Value::String),
            );
            row.insert(
                "target".to_owned(),
                target.map_or(Value::Null, Value::String),
            );
            row.insert("kind".to_owned(), Value::String("call".to_owned()));
            row.insert(
                "candidates".to_owned(),
                data.get("targets")
                    .cloned()
                    .unwrap_or_else(|| Value::Array(Vec::new())),
            );
            row.insert("resolution".to_owned(), Value::String(resolution));
            row.insert("evidence".to_owned(), Value::Array(evidence));
            rows.push(row);
        }
    }
    rows.extend(build_connector_call_rows(topology, locations)?);
    Ok(rows)
}

fn build_connector_call_rows(
    topology: &Map<String, Value>,
    locations: &Map<String, Value>,
) -> Result<Vec<Map<String, Value>>, String> {
    let mut rows = Vec::new();
    for conn in array_objs(topology.get("connectors")) {
        let scope = text_or(conn.get("source_part"), "");
        let source = opt_text(conn.get("source_definition_id"))
            .filter(|s| !s.is_empty())
            .map(|id| record_key("definition", &id, Some(&scope)))
            .transpose()?;
        let mut target = None;
        let mut sites: Vec<(String, &'static str, Option<String>)> = vec![
            (
                scope.clone(),
                "call_evidence",
                opt_text(conn.get("call_evidence")),
            ),
            (
                scope.clone(),
                "import_evidence",
                opt_text(conn.get("import_evidence")),
            ),
        ];
        if let Some(entry) = conn
            .get("target")
            .and_then(Value::as_object)
            .filter(|_| conn.get("state").and_then(Value::as_str) == Some("measured"))
        {
            let part = text_or(entry.get("part"), "");
            target = opt_text(entry.get("definition_id"))
                .filter(|s| !s.is_empty())
                .map(|id| record_key("definition", &id, Some(&part)))
                .transpose()?;
            sites.push((
                part.clone(),
                "definition_evidence",
                opt_text(entry.get("definition_evidence")),
            ));
            if conn.get("kind").and_then(Value::as_str) == Some("http") {
                push_http_connector_sites(entry, &part, &mut sites);
            }
        }
        let evidence = collect_connector_evidence(&sites, locations);
        let linked = source.is_some() && target.is_some() && evidence.len() == sites.len();
        let kind_str = text_or(conn.get("kind"), "");
        let call_ev = text_or(conn.get("call_evidence"), "");
        let mut row = Map::new();
        row.insert(
            "id".to_owned(),
            Value::String(format!("[\"connector\", \"{kind_str}\", \"{call_ev}\"]")),
        );
        row.insert("part".to_owned(), Value::String(scope));
        row.insert("connector".to_owned(), Value::Object((*conn).clone()));
        row.insert(
            "source".to_owned(),
            source.map_or(Value::Null, Value::String),
        );
        row.insert(
            "target".to_owned(),
            if linked {
                target.map_or(Value::Null, Value::String)
            } else {
                Value::Null
            },
        );
        row.insert(
            "resolution".to_owned(),
            Value::String(if linked { "resolved" } else { "unresolved" }.to_owned()),
        );
        row.insert("evidence".to_owned(), Value::Array(evidence));
        rows.push(row);
    }
    Ok(rows)
}

fn push_http_connector_sites(
    entry: &Map<String, Value>,
    part: &str,
    sites: &mut Vec<(String, &'static str, Option<String>)>,
) {
    sites.push((
        part.to_owned(),
        "route_evidence",
        opt_text(entry.get("route_evidence")),
    ));
    for r in entry
        .get("registration_evidence")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        sites.push((part.to_owned(), "registration_evidence", Some(r.to_owned())));
    }
}

fn collect_connector_evidence(
    sites: &[(String, &'static str, Option<String>)],
    locations: &Map<String, Value>,
) -> Vec<Value> {
    let mut evidence = Vec::new();
    for (part, role, receipt) in sites {
        let Some(r) = receipt else {
            continue;
        };
        let Some(mut item) = evidence_location(locations, r) else {
            continue;
        };
        if item
            .get("line")
            .and_then(Value::as_i64)
            .is_some_and(|l| l > 0)
        {
            item.insert("part".to_owned(), Value::String(part.clone()));
            item.insert("role".to_owned(), Value::String((*role).to_owned()));
            evidence.push(Value::Object(item));
        }
    }
    evidence
}

pub(crate) fn build_source_call_rows(
    topology: &Map<String, Value>,
    locations: &Map<String, Value>,
) -> Result<Vec<Map<String, Value>>, String> {
    let mut rows = Vec::new();
    for part_obj in array_objs(topology.get("explorer")) {
        let scope = part_obj.get("part").cloned().unwrap_or(Value::Null);
        for sc in array_objs(part_obj.get("source_call_candidates")) {
            let site = text_or(sc.get("call_evidence"), "");
            let decl = text_or(sc.get("declaration_evidence"), "");
            let id = format!(
                "[\"source_call\", {}, {}, {}]",
                serde_json::to_string(&scope).map_err(|e| e.to_string())?,
                serde_json::to_string(&site).map_err(|e| e.to_string())?,
                serde_json::to_string(&decl).map_err(|e| e.to_string())?
            );
            let ev = [(site, "call_site"), (decl, "declaration")]
                .into_iter()
                .filter_map(|(key, role)| {
                    let mut item = evidence_location(locations, &key)?;
                    item.insert("role".to_owned(), Value::String(role.to_owned()));
                    Some(Value::Object(item))
                })
                .collect();
            let mut row = (*sc).clone();
            row.insert("id".to_owned(), Value::String(id));
            row.insert("part".to_owned(), scope.clone());
            row.insert(
                "source".to_owned(),
                sc.get("source_module").cloned().unwrap_or(Value::Null),
            );
            row.insert(
                "target".to_owned(),
                sc.get("target_module").cloned().unwrap_or(Value::Null),
            );
            row.insert(
                "declaration".to_owned(),
                sc.get("target").cloned().unwrap_or(Value::Null),
            );
            row.insert(
                "resolution".to_owned(),
                Value::String("candidate".to_owned()),
            );
            row.insert("evidence".to_owned(), Value::Array(ev));
            rows.push(row);
        }
    }
    Ok(rows)
}

pub(crate) fn build_import_site_rows(
    topology: &Map<String, Value>,
    locations: &Map<String, Value>,
) -> Vec<Map<String, Value>> {
    let mut rows = Vec::new();
    for part_obj in array_objs(topology.get("explorer")) {
        let scope = part_obj.get("part").cloned().unwrap_or(Value::Null);
        for imp in array_objs(part_obj.get("imports")) {
            rows.push(import_row(
                imp,
                Some(scope.clone()),
                fact_locations(imp, locations),
            ));
        }
    }
    rows
}

pub(crate) fn import_row(
    import: &Map<String, Value>,
    part: Option<Value>,
    evidence: Vec<Value>,
) -> Map<String, Value> {
    let mut row = import.clone();
    row.insert(
        "fact_id".to_owned(),
        import.get("id").cloned().unwrap_or(Value::Null),
    );
    if let Some(part) = part {
        row.insert("part".to_owned(), part);
    }
    for (endpoint, module) in [("source", "source_module"), ("target", "target_module")] {
        row.insert(
            endpoint.to_owned(),
            import.get(module).cloned().unwrap_or(Value::Null),
        );
    }
    row.insert("evidence".to_owned(), Value::Array(evidence));
    row
}

fn fact_locations(record: &Map<String, Value>, locations: &Map<String, Value>) -> Vec<Value> {
    let Some(ids) = record.get("evidence_ids").and_then(Value::as_array) else {
        return Vec::new();
    };
    ids.iter()
        .filter_map(Value::as_str)
        .filter_map(|id| evidence_location(locations, id).map(Value::Object))
        .collect()
}

fn evidence_location(locations: &Map<String, Value>, id: &str) -> Option<Map<String, Value>> {
    let mut site = locations.get(id)?.as_object()?.clone();
    site.insert("evidence_id".to_owned(), Value::String(id.to_owned()));
    Some(site)
}

pub(crate) fn update_import_targets(
    topology: &Map<String, Value>,
    ctx: &mut BuiltGraphContext,
    targets: &std::collections::BTreeMap<String, std::collections::BTreeSet<String>>,
    partial: &std::collections::BTreeSet<String>,
    complete: &std::collections::BTreeSet<Option<String>>,
) -> Result<(), String> {
    for inv in array_objs(topology.get("explorer")) {
        if inv.get("imports").is_none_or(Value::is_null) {
            continue;
        }
        let scope = opt_text(inv.get("part"));
        for file in array_objs(inv.get("files")) {
            let mod_name = text_or(file.get("module"), "");
            let path = text_or(file.get("path"), "");
            let key = record_key("module", &mod_name, scope.as_deref())?;
            let Some(&idx) = ctx.elem_index_by_id_path.get(&(key.clone(), path)) else {
                continue;
            };
            let count = targets.get(&key).map_or(0, std::collections::BTreeSet::len) as i64;
            let lower_bound = !complete.contains(&scope) || partial.contains(&key);
            let hint = metric_hint(count, 15, None, 30, lower_bound);
            if let Ok(mut obj) = serde_json::from_str::<Map<String, Value>>(&ctx.elements[idx].body)
            {
                obj.insert("import_targets".to_owned(), hint);
                ctx.elements[idx].body = serde_json::to_string(&obj).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

pub(super) fn build_evidence_sites(
    row: &Map<String, Value>,
    part: Option<&str>,
    locations: &Map<String, Value>,
    part_ids: Option<&BTreeSet<String>>,
) -> (Vec<EvidenceSite>, bool) {
    let mut refs = Vec::new();
    for ev in row
        .get("evidence")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some((path, line, end_line, col)) = extract_site_coords(Some(ev)) {
            let ev_part = opt_text(ev.get("part")).or_else(|| part.map(str::to_owned));
            let role = opt_text(ev.get("role"));
            let ev_id = opt_text(ev.get("evidence_id"));
            refs.push(EvidenceSite {
                path,
                line,
                end_line,
                col,
                role,
                part: ev_part,
                evidence_id: ev_id,
            });
        }
    }
    resolve_origin_sites(row, refs, locations, part_ids)
}

pub(crate) fn resolve_display_names(
    is_domain: bool,
    base_kind: RelationKind,
    raw_source: Option<String>,
    raw_target: Option<String>,
    source: Option<&str>,
    target: Option<&str>,
    elem_meta: &BTreeMap<String, (String, String)>,
) -> (Option<String>, Option<String>) {
    if is_domain {
        return (raw_source, raw_target);
    }
    if base_kind == RelationKind::Call {
        let sn = source
            .and_then(|s| elem_meta.get(s))
            .map(|(n, _)| n.clone());
        let tn = target
            .and_then(|t| elem_meta.get(t))
            .map(|(n, _)| n.clone());
        return (sn, tn);
    }
    (raw_source, raw_target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base_store::graph_rows::build_elements;
    use crate::base_store::location_index::LocationIndex;
    use serde_json::json;

    #[test]
    fn line_previews_keep_both_original_sites_and_report_a_missing_origin() {
        let row = json!({
            "evidence": [
                {"path": "m.rs", "line": 4, "evidence_id": "one"},
                {"path": "m.rs", "line": 4, "evidence_id": "two"}
            ],
            "origin_facts_complete": true,
            "origin_facts": [{"id": "fact", "evidence_ids": ["one", "two", "missing"]}]
        });
        let locations = json!({
            "one": {"path": "m.rs", "line": 4, "column": 3},
            "two": {"path": "m.rs", "line": 4, "column": 9}
        });
        let (sites, incomplete) = build_evidence_sites(
            row.as_object().unwrap(),
            None,
            locations.as_object().unwrap(),
            None,
        );
        assert!(incomplete);
        let pairs: Vec<_> = sites
            .iter()
            .map(|s| (s.evidence_id.as_deref(), s.col))
            .collect();
        assert_eq!(pairs, [(Some("one"), Some(3)), (Some("two"), Some(9))]);
    }

    #[test]
    fn missing_declaration_does_not_create_a_source_site() {
        let topology = json!({"explorer": [{"source_call_candidates": [{
            "call_evidence": "call", "declaration_evidence": "missing"
        }]}]});
        let locations = json!({"call": {"path": "app.py", "line": 4}});
        let rows = build_source_call_rows(
            topology.as_object().unwrap(),
            locations.as_object().unwrap(),
        )
        .unwrap();
        assert_eq!(rows[0]["resolution"], "candidate");
        assert_eq!(
            rows[0]["evidence"],
            json!([{
                "path": "app.py", "line": 4, "role": "call_site", "evidence_id": "call"
            }])
        );
    }

    #[test]
    fn call_name_resolution_does_not_bind_a_target_endpoint() {
        let call = json!({
            "id": "SITE-probe", "source_definition_id": "SYM-caller",
            "expression": "_port_or_default", "status": "resolved",
            "targets": ["httpx._client._port_or_default"], "evidence_ids": ["EVD-call"],
            "target_definition_id": null
        });
        let mut linked = call.clone();
        linked["target_definition_id"] = json!("SYM-port");
        let topology = json!({"explorer": [{"calls": [call, linked]}]});
        let locations = json!({"EVD-call": {"path": "httpx/_client.py", "line": 90}});
        let topo = topology.as_object().unwrap();
        let ctx = build_elements(topo, &mut LocationIndex::new(BTreeMap::new())).unwrap();
        let rows = build_call_rows(topo, &ctx, locations.as_object().unwrap()).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows[0]["target"].is_null());
        assert_eq!(rows[0]["resolution"], "unresolved");
        assert_eq!(rows[0]["status"], "resolved");
        assert_eq!(rows[0]["candidates"], call["targets"]);
        assert_eq!(
            rows[0]["evidence"],
            json!([{
                "path": "httpx/_client.py", "line": 90, "evidence_id": "EVD-call"
            }])
        );
        assert_eq!(rows[1]["target"], "definition:SYM-port");
        assert_eq!(rows[1]["resolution"], "resolved");
    }
}
