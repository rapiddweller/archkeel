// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Record expanders producing pre-normalized `call`, `connector`, `source_call`, and `import_site` rows.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_store::{RelationEvidenceRow, RelationRow};
use serde_json::{Map, Value};

use super::location_index::{
    array_objs, extract_site_coords, opt_text, record_key, resolve_origin_sites, text_or,
    EvidenceSite, LocationIndex,
};
use super::metrics::{metric_hint, resolve_module_endpoint, BuiltGraphContext};
use super::relation_rows::{build_relation_body, SectionKind};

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
        let Some(place) = locations.get(r).and_then(Value::as_object) else {
            continue;
        };
        if place
            .get("line")
            .and_then(Value::as_i64)
            .is_some_and(|l| l > 0)
        {
            let mut item = place.clone();
            item.insert("part".to_owned(), Value::String(part.clone()));
            item.insert("role".to_owned(), Value::String((*role).to_owned()));
            item.insert("evidence_id".to_owned(), Value::String(r.clone()));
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
            let mut ev = Vec::new();
            for (k, role) in [(site, "call_site"), (decl, "declaration")] {
                let mut item = locations
                    .get(&k)
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                item.insert("role".to_owned(), Value::String(role.to_owned()));
                ev.push(Value::Object(item));
            }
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

pub(crate) fn build_import_site_rows(topology: &Map<String, Value>) -> Vec<Map<String, Value>> {
    let locations = topology
        .get("locations")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut rows = Vec::new();
    for part_obj in array_objs(topology.get("explorer")) {
        let scope = part_obj.get("part").cloned().unwrap_or(Value::Null);
        for imp in array_objs(part_obj.get("imports")) {
            let mut row = (*imp).clone();
            row.insert(
                "fact_id".to_owned(),
                imp.get("id").cloned().unwrap_or(Value::Null),
            );
            row.insert("part".to_owned(), scope.clone());
            row.insert(
                "source".to_owned(),
                imp.get("source_module").cloned().unwrap_or(Value::Null),
            );
            row.insert(
                "target".to_owned(),
                imp.get("target_module").cloned().unwrap_or(Value::Null),
            );
            row.insert(
                "evidence".to_owned(),
                Value::Array(fact_locations(imp, &locations)),
            );
            rows.push(row);
        }
    }
    rows
}

fn fact_locations(record: &Map<String, Value>, locations: &Map<String, Value>) -> Vec<Value> {
    let Some(ids) = record.get("evidence_ids").and_then(Value::as_array) else {
        return Vec::new();
    };
    ids.iter()
        .filter_map(Value::as_str)
        .filter_map(|id| locations.get(id).cloned())
        .collect()
}

pub(crate) fn build_requires_uses(eff: &Value) -> Value {
    let mut uses = Vec::new();
    for entry in array_objs(Some(eff)) {
        let mut u = Map::new();
        u.insert(
            "type".to_owned(),
            Value::String(text_or(entry.get("type_name"), "")),
        );
        u.insert(
            "members".to_owned(),
            entry
                .get("members")
                .cloned()
                .unwrap_or_else(|| Value::Array(Vec::new())),
        );
        if entry.get("projection") == Some(&Value::Bool(true)) {
            u.insert("projection".to_owned(), Value::Bool(true));
        }
        uses.push(Value::Object(u));
    }
    Value::Array(uses)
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

pub(crate) fn build_evidence_sites(
    row: &Map<String, Value>,
    part: Option<&str>,
    locations: &Map<String, Value>,
    part_ids: Option<&BTreeSet<String>>,
    index: &mut LocationIndex,
) -> (Vec<EvidenceSite>, bool) {
    let mut refs = Vec::new();
    for ev in array_objs(row.get("evidence")) {
        if let Some((path, line, end_line, col)) =
            extract_site_coords(Some(&Value::Object(ev.clone())))
        {
            let (loc_id, ref_id) = index.register_location(&path, line, end_line, col);
            let ev_part = opt_text(ev.get("part")).or_else(|| part.map(str::to_owned));
            let role = opt_text(ev.get("role"));
            let ev_id = opt_text(ev.get("evidence_id"));
            refs.push(EvidenceSite {
                loc_id,
                ref_id,
                path,
                line,
                role,
                part: ev_part,
                evidence_id: ev_id,
            });
        }
    }
    let parts_opt = part_ids.map(|s| s.iter().cloned().collect());
    resolve_origin_sites(row, refs, locations, parts_opt.as_ref(), index)
}

pub(crate) fn resolve_display_names(
    is_domain: bool,
    base_kind: &str,
    raw_source: Option<String>,
    raw_target: Option<String>,
    source: Option<&str>,
    target: Option<&str>,
    elem_meta: &BTreeMap<String, (String, String)>,
) -> (Option<String>, Option<String>) {
    if is_domain {
        return (raw_source, raw_target);
    }
    if base_kind == "call" {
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

#[expect(
    clippy::too_many_arguments,
    reason = "shared relation row builder for Base and Code stores"
)]
pub(crate) fn build_relation_with_evidence(
    section: SectionKind,
    base_kind: &str,
    relation_kind: &str,
    has_domain: bool,
    key: String,
    row: &Map<String, Value>,
    raw_source: Option<String>,
    raw_target: Option<String>,
    source: Option<String>,
    target: Option<String>,
    part: Option<String>,
    ctx: &BuiltGraphContext,
    locations: &Map<String, Value>,
    part_ids: Option<&BTreeSet<String>>,
    index: &mut LocationIndex,
) -> Result<(RelationRow, Vec<RelationEvidenceRow>), String> {
    let (refs, incomplete) = build_evidence_sites(row, part.as_deref(), locations, part_ids, index);
    let primary_loc_id = refs.first().map(|r| r.loc_id);
    let ev_count = i64::try_from(refs.len()).unwrap_or(i64::MAX);
    let evidence_rows: Vec<RelationEvidenceRow> = refs
        .into_iter()
        .enumerate()
        .map(|(seq, r)| RelationEvidenceRow {
            relation_id: key.clone(),
            seq: i64::try_from(seq).unwrap_or(i64::MAX),
            loc_id: r.loc_id,
            role: r.role,
            part: r.part,
        })
        .collect();

    let (source_name, target_name) = resolve_display_names(
        has_domain,
        base_kind,
        raw_source,
        raw_target,
        source.as_deref(),
        target.as_deref(),
        &ctx.elem_meta,
    );

    let stored_res = opt_text(row.get("resolution")).unwrap_or_else(|| "declared".to_owned());
    let fact_id = opt_text(row.get("fact_id"));
    let edge_id = matches!(
        section,
        SectionKind::ModuleImport | SectionKind::ComponentImport
    )
    .then(|| opt_text(row.get("id")))
    .flatten()
    .or_else(|| opt_text(row.get("edge_id")));
    let body_json = build_relation_body(row, section, edge_id.as_deref(), incomplete)?;
    let count = row.get("count").and_then(Value::as_i64).unwrap_or(1);

    let relation = RelationRow {
        id: key,
        source: source.unwrap_or_default(),
        target,
        kind: relation_kind.to_owned(),
        part,
        resolution: Some(stored_res),
        fact_id,
        edge_id,
        loc_id: primary_loc_id,
        count,
        evidence_count: ev_count,
        origin_incomplete: incomplete,
        source_name,
        target_name,
        body: body_json,
    };
    Ok((relation, evidence_rows))
}
