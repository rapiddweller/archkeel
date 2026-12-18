// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Code-layer span extraction, module/symbol delta projection, and orchestration.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_store::{CodeBodyRow, CodeTables};
use serde_json::{Map, Value};

use super::files::{build_code_coverage, build_code_files};
use super::navigation::{build_navigation_and_gaps, collect_locations};
use super::relations::project_code_relations;
use super::{CodePartInput, CodeStoreContext, DefinitionBodyTarget};
use crate::base_store::location_index::{
    array_objs, extract_site_coords, is_sha256_hex, opt_text, record_key, text_or, LocationIndex,
};
use crate::base_store::metrics::{
    file_fields, line_counts, measure_map, push_element, BuiltGraphContext, MeasureMap,
};
use crate::base_store::symbol_rows::{collect_symbol_anchor, resolve_symbol_owner};

const CODE_SYMBOL_FIELDS: &[&str] = &[
    "id",
    "kind",
    "qualified_name",
    "module",
    "module_file",
    "lexical_parent_id",
    "is_test",
    "body_end_line",
    "evidence_ids",
];

#[derive(Default)]
pub(crate) struct PartInventoryCounts {
    pub(crate) definitions: BTreeMap<(Option<String>, String), (i64, i64)>,
    pub(crate) relations: BTreeMap<(Option<String>, String), (i64, i64, i64)>,
    pub(crate) test_definitions: i64,
    pub(crate) unlinked_calls: i64,
    pub(crate) source_candidates: i64,
}

pub(crate) fn collect_spans(
    code_parts: &[CodePartInput<'_>],
    file_digests: &BTreeMap<String, String>,
) -> Result<Vec<DefinitionBodyTarget>, String> {
    let locations = collect_locations(code_parts);
    let mut targets = Vec::new();
    for part in code_parts {
        let val = serde_json::to_value(part.explorer).map_err(|e| e.to_string())?;
        let Some(exp) = val.as_object() else {
            continue;
        };
        let scope = part
            .part_id
            .map(str::to_owned)
            .or_else(|| opt_text(exp.get("part")));
        for sym in array_objs(exp.get("symbols")) {
            let Some(_) = sym.get("qualified_name").and_then(Value::as_str) else {
                continue;
            };
            let Some(_) = sym
                .get("module")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let Some(ev_ids) = sym.get("evidence_ids").and_then(Value::as_array) else {
                continue;
            };
            let valid: Vec<_> = ev_ids
                .iter()
                .filter_map(Value::as_str)
                .filter_map(|eid| extract_site_coords(locations.get(eid)))
                .collect();
            if valid.len() != 1 {
                continue;
            }
            let (path, start, end_opt, _) = &valid[0];
            if !file_digests.get(path).is_some_and(|d| is_sha256_hex(d)) {
                continue;
            }
            let Ok(start_line) = usize::try_from(*start) else {
                continue;
            };
            let mut end = end_opt.filter(|&e| e >= 1).unwrap_or(*start).max(*start);
            if let Some(bel) = sym
                .get("body_end_line")
                .and_then(Value::as_i64)
                .filter(|&b| b > 0)
            {
                end = end.max(bel);
            }
            let Ok(end_line) = usize::try_from(end) else {
                continue;
            };
            let sym_id = text_or(sym.get("id"), "");
            let id = record_key("definition", &sym_id, scope.as_deref())?;
            targets.push(DefinitionBodyTarget {
                id,
                path: path.clone(),
                start_line,
                end_line,
            });
        }
    }
    Ok(targets)
}

pub(crate) fn build_code_tables(
    code_parts: &[CodePartInput<'_>],
    context: &CodeStoreContext<'_>,
) -> Result<CodeTables, String> {
    let nav = build_navigation_and_gaps(code_parts, context.project_gaps)?;
    let exp_maps = serialize_explorers(code_parts)?;
    let mut topo_stub = Map::new();
    topo_stub.insert(
        "explorer".to_owned(),
        Value::Array(exp_maps.iter().cloned().map(Value::Object).collect()),
    );
    topo_stub.insert("locations".to_owned(), Value::Object(nav.locations.clone()));

    let lines = line_counts(&topo_stub);
    let measures = measure_map(&topo_stub)?;
    let mut index = LocationIndex::with_base(
        context.file_digests.clone(),
        context.base_delta.location_refs.clone(),
        context.base_delta.max_file_id,
    );
    let mut ctx = BuiltGraphContext {
        elements: Vec::new(),
        elem_meta: BTreeMap::new(),
        elem_index_by_id_path: BTreeMap::new(),
        module_fact_ids: BTreeMap::new(),
    };
    let mut counts = PartInventoryCounts::default();

    project_code_modules(
        &exp_maps,
        &measures,
        &lines,
        &context.base_delta.element_ids,
        &mut index,
        &mut ctx,
    )?;
    project_code_symbols(
        &exp_maps,
        &nav.locations,
        &context.base_delta.element_ids,
        &mut index,
        &mut ctx,
        &mut counts,
    )?;

    let (code_relations, code_evidence, superseded) = project_code_relations(
        code_parts,
        &exp_maps,
        &topo_stub,
        &nav.locations,
        &nav.links_by_part,
        context,
        &mut index,
        &mut ctx,
        &mut counts,
    )?;

    let (source_file, location) = index.into_rows();
    let code_file = build_code_files(code_parts, &exp_maps, &counts, &nav.gapped_paths, context);
    let code_body = context
        .body_digests
        .iter()
        .map(|(id, digest)| CodeBodyRow {
            id: id.clone(),
            digest: digest.clone(),
        })
        .collect();
    let code_coverage = Some(build_code_coverage(code_parts, &counts)?);

    Ok(CodeTables {
        source_file,
        location,
        code_file,
        code_file_gap: nav.code_file_gap,
        code_body,
        code_element: ctx.elements,
        code_relation: code_relations,
        code_relation_evidence: code_evidence,
        code_superseded_relation: superseded,
        code_navigation: nav.code_navigation,
        code_coverage,
    })
}

fn serialize_explorers(
    code_parts: &[CodePartInput<'_>],
) -> Result<Vec<Map<String, Value>>, String> {
    let mut out = Vec::with_capacity(code_parts.len());
    for part in code_parts {
        let mut obj = match serde_json::to_value(part.explorer).map_err(|e| e.to_string())? {
            Value::Object(m) => m,
            _ => return Err("explorer part did not serialize to a JSON object".to_owned()),
        };
        if let Some(pid) = part.part_id {
            obj.insert("part".to_owned(), Value::String(pid.to_owned()));
        }
        out.push(obj);
    }
    Ok(out)
}

fn project_code_modules(
    exp_maps: &[Map<String, Value>],
    measures: &MeasureMap,
    lines: &BTreeMap<String, i64>,
    base_element_ids: &BTreeSet<String>,
    index: &mut LocationIndex,
    ctx: &mut BuiltGraphContext,
) -> Result<(), String> {
    let mut seen_keys = BTreeSet::new();
    for part_obj in exp_maps {
        let scope = opt_text(part_obj.get("part"));
        let mut observed = BTreeSet::new();
        for file in array_objs(part_obj.get("files")) {
            let mod_name = text_or(file.get("module"), "");
            if scope.is_some() && !observed.insert(mod_name.clone()) {
                return Err(format!("repeated module {mod_name}"));
            }
            let key = record_key("module", &mod_name, scope.as_deref())?;
            let fact_id = opt_text(file.get("id"));
            ctx.module_fact_ids.insert(key.clone(), fact_id);
            ctx.elem_meta
                .insert(key.clone(), (mod_name.clone(), "system".to_owned()));
            if base_element_ids.contains(&key) || !seen_keys.insert(key.clone()) {
                continue;
            }
            let path = text_or(file.get("path"), "");
            let (fields, source_loc_id) = file_fields(&key, &path, measures, lines, index)?;
            let mut body: Map<String, Value> = fields.into_iter().collect();
            body.insert("path".to_owned(), Value::String(path));
            if let Some(lang) = part_obj.get("language") {
                body.insert("language".to_owned(), lang.clone());
            }
            body.insert("ownership".to_owned(), Value::String("unknown".to_owned()));
            if let Some(p) = &scope {
                body.insert("part".to_owned(), Value::String(p.clone()));
            }
            if let Some(fid) = file.get("id") {
                body.insert("fact_id".to_owned(), fid.clone());
            }
            if let Some(ev) = file.get("evidence_id") {
                body.insert("evidence_id".to_owned(), ev.clone());
            }
            push_element(
                ctx,
                &key,
                &mod_name,
                "module",
                "system",
                source_loc_id,
                body,
            )?;
        }
    }
    Ok(())
}

fn project_code_symbols(
    exp_maps: &[Map<String, Value>],
    locations: &Map<String, Value>,
    base_element_ids: &BTreeSet<String>,
    index: &mut LocationIndex,
    ctx: &mut BuiltGraphContext,
    counts: &mut PartInventoryCounts,
) -> Result<(), String> {
    let mut seen_keys = BTreeSet::new();
    for part_obj in exp_maps {
        let scope = opt_text(part_obj.get("part"));
        let language = part_obj.get("language");
        for sym in array_objs(part_obj.get("symbols")) {
            project_one_symbol(
                sym,
                &scope,
                language,
                locations,
                base_element_ids,
                &mut seen_keys,
                index,
                ctx,
                counts,
            )?;
        }
    }
    Ok(())
}

#[expect(
    clippy::too_many_arguments,
    reason = "single-symbol projection shares graph, location, and coverage accumulators"
)]
fn project_one_symbol(
    sym: &Map<String, Value>,
    scope: &Option<String>,
    language: Option<&Value>,
    locations: &Map<String, Value>,
    base_element_ids: &BTreeSet<String>,
    seen_keys: &mut BTreeSet<String>,
    index: &mut LocationIndex,
    ctx: &mut BuiltGraphContext,
    counts: &mut PartInventoryCounts,
) -> Result<(), String> {
    let Some(qname) = sym.get("qualified_name").and_then(Value::as_str) else {
        return Ok(());
    };
    let Some(module_name) = sym
        .get("module")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    else {
        return Ok(());
    };
    let sym_id = text_or(sym.get("id"), "");
    let key = record_key("definition", &sym_id, scope.as_deref())?;
    let owner = resolve_symbol_owner(sym, module_name, scope.as_deref(), ctx)?;
    ctx.elem_meta.insert(
        key.clone(),
        (
            qname.to_owned(),
            owner.clone().unwrap_or_else(|| "system".to_owned()),
        ),
    );
    let is_test = sym.get("is_test").and_then(Value::as_bool) == Some(true);
    if is_test {
        counts.test_definitions += 1;
    }
    if let Some(decl_path) = first_evidence_path(sym, locations) {
        let entry = counts
            .definitions
            .entry((scope.clone(), decl_path))
            .or_insert((0, 0));
        entry.0 += 1;
        entry.1 += i64::from(is_test);
    }

    if base_element_ids.contains(&key) || !seen_keys.insert(key.clone()) {
        return Ok(());
    }
    let mut body = Map::new();
    for field in CODE_SYMBOL_FIELDS {
        if let Some(val) = sym.get(*field) {
            body.insert((*field).to_owned(), val.clone());
        }
    }
    let (source_loc_id, anchor_ref, declaration_evidence) =
        collect_symbol_anchor(&body, Some(locations), index);
    body.insert("fact_id".to_owned(), Value::String(sym_id));
    if let Some(short) = qname.rsplit('.').next() {
        body.insert("display_name".to_owned(), Value::String(short.to_owned()));
    }
    if let Some(r) = anchor_ref {
        body.insert("source".to_owned(), Value::String(r));
    }
    if let Some(lang) = language {
        body.insert("language".to_owned(), lang.clone());
    }
    if let Some(p) = scope {
        body.insert("part".to_owned(), Value::String(p.clone()));
    }
    if declaration_evidence.len() > 1 {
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
    )
}

fn first_evidence_path(sym: &Map<String, Value>, locations: &Map<String, Value>) -> Option<String> {
    let ev_ids = sym.get("evidence_ids")?.as_array()?;
    for eid in ev_ids.iter().filter_map(Value::as_str) {
        if let Some((path, _, _, _)) = extract_site_coords(locations.get(eid)) {
            return Some(path);
        }
    }
    None
}
