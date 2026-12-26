// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Element projection (`part`, `component`, `module`) and body slimming.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::location_index::{array_objs, opt_text, record_key, text_or, LocationIndex};
use super::metrics::{
    file_fields, line_counts, measure_map, metric_hint, push_element, BuiltGraphContext, MeasureMap,
};
use super::symbol_rows::build_symbols;

struct ComponentRollups {
    comp_parts: BTreeMap<String, BTreeSet<String>>,
    unknown_parts: BTreeSet<String>,
    comp_langs: BTreeMap<String, BTreeSet<String>>,
    unknown_langs: BTreeSet<String>,
}

pub(crate) fn build_elements(
    topology: &Map<String, Value>,
    index: &mut LocationIndex,
) -> Result<BuiltGraphContext, String> {
    let mut ctx = BuiltGraphContext {
        elements: Vec::new(),
        elem_meta: BTreeMap::new(),
        elem_index_by_id_path: BTreeMap::new(),
        module_fact_ids: BTreeMap::new(),
    };
    let parts = array_objs(topology.get("system_parts"));
    let part_ids: BTreeSet<String> = parts.iter().filter_map(|p| opt_text(p.get("id"))).collect();
    let modules = array_objs(topology.get("modules"));
    let components = array_objs(topology.get("components"));
    let rollups = collect_component_rollups(&modules, &components);

    for part in &parts {
        push_part_element(part, &modules, &mut ctx)?;
    }
    let interfaces = declared_interface_metrics(topology);
    for comp in &components {
        push_component_element(comp, &part_ids, &rollups, &interfaces, &mut ctx)?;
    }

    let lines = line_counts(topology);
    let measures = measure_map(topology)?;
    let mut module_keys = push_declared_modules(&modules, &measures, &lines, index, &mut ctx)?;
    let explorer = array_objs(topology.get("explorer"));
    push_unassigned_modules(
        &explorer,
        &part_ids,
        &measures,
        &lines,
        &mut module_keys,
        index,
        &mut ctx,
    )?;
    build_symbols(topology, &explorer, index, &mut ctx)?;
    Ok(ctx)
}

fn push_declared_modules(
    modules: &[&Map<String, Value>],
    measures: &MeasureMap,
    lines: &BTreeMap<String, i64>,
    index: &mut LocationIndex,
    ctx: &mut BuiltGraphContext,
) -> Result<BTreeSet<String>, String> {
    let mut module_keys = BTreeSet::new();
    for m in modules {
        let name = text_or(m.get("name"), "");
        let part = opt_text(m.get("part"));
        let key = record_key("module", &name, part.as_deref())?;
        let owner = opt_text(m.get("component"))
            .map(|c| record_key("component", &c, None))
            .transpose()?;
        let path = text_or(m.get("path"), "");
        let (fields, source_loc_id) = file_fields(&key, &path, measures, lines, index)?;
        let mut body = (*m).clone();
        body.insert(
            "component".to_owned(),
            owner
                .as_deref()
                .map_or(Value::Null, |o| Value::String(o.to_owned())),
        );
        for (k, v) in fields {
            body.insert(k, v);
        }
        ctx.module_fact_ids
            .insert(key.clone(), opt_text(m.get("fact_id")));
        push_element(
            ctx,
            &key,
            &name,
            "module",
            owner.as_deref().unwrap_or("system"),
            source_loc_id,
            body,
        )?;
        module_keys.insert(key);
    }
    Ok(module_keys)
}

fn push_unassigned_modules(
    explorer: &[&Map<String, Value>],
    part_ids: &BTreeSet<String>,
    measures: &MeasureMap,
    lines: &BTreeMap<String, i64>,
    module_keys: &mut BTreeSet<String>,
    index: &mut LocationIndex,
    ctx: &mut BuiltGraphContext,
) -> Result<(), String> {
    for part_obj in explorer {
        let scope = opt_text(part_obj.get("part"));
        if !part_ids.is_empty() && !scope.as_ref().is_some_and(|s| part_ids.contains(s)) {
            return Err("invalid Explorer part".to_owned());
        }
        let mut observed: BTreeSet<String> = BTreeSet::new();
        for file in array_objs(part_obj.get("files")) {
            let mod_name = text_or(file.get("module"), "");
            if scope.is_some() && !observed.insert(mod_name.clone()) {
                return Err(format!("repeated module {mod_name}"));
            }
            let key = record_key("module", &mod_name, scope.as_deref())?;
            if module_keys.contains(&key) {
                continue;
            }
            let path = text_or(file.get("path"), "");
            let (fields, source_loc_id) = file_fields(&key, &path, measures, lines, index)?;
            let body = unassigned_module_body(
                fields,
                path,
                part_obj.get("language"),
                scope.as_deref(),
                file,
            );
            ctx.module_fact_ids
                .insert(key.clone(), opt_text(file.get("id")));
            push_element(
                ctx,
                &key,
                &mod_name,
                "module",
                "system",
                source_loc_id,
                body,
            )?;
            module_keys.insert(key);
        }
    }
    Ok(())
}

pub(crate) fn unassigned_module_body(
    fields: Vec<(String, Value)>,
    path: String,
    language: Option<&Value>,
    scope: Option<&str>,
    file: &Map<String, Value>,
) -> Map<String, Value> {
    let mut body: Map<String, Value> = fields.into_iter().collect();
    body.insert("path".to_owned(), Value::String(path));
    if let Some(lang) = language {
        body.insert("language".to_owned(), lang.clone());
    }
    body.insert("ownership".to_owned(), Value::String("unknown".to_owned()));
    if let Some(part) = scope {
        body.insert("part".to_owned(), Value::String(part.to_owned()));
    }
    if let Some(id) = file.get("id") {
        body.insert("fact_id".to_owned(), id.clone());
    }
    if let Some(evidence) = file.get("evidence_id") {
        body.insert("evidence_id".to_owned(), evidence.clone());
    }
    body
}

fn collect_component_rollups(
    modules: &[&Map<String, Value>],
    components: &[&Map<String, Value>],
) -> ComponentRollups {
    let parents: BTreeMap<String, Option<String>> = components
        .iter()
        .filter_map(|c| Some((opt_text(c.get("id"))?, opt_text(c.get("parent")))))
        .collect();
    let mut comp_parts: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut unknown_parts: BTreeSet<String> = BTreeSet::new();
    let mut comp_langs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut unknown_langs: BTreeSet<String> = BTreeSet::new();

    for m in modules {
        let Some(owner_init) = opt_text(m.get("component")) else {
            continue;
        };
        if let Some(part) = opt_text(m.get("part")) {
            comp_parts
                .entry(owner_init.clone())
                .or_default()
                .insert(part);
        } else {
            unknown_parts.insert(owner_init.clone());
        }
        let lang = opt_text(m.get("language")).filter(|s| !s.is_empty());
        let mut seen = BTreeSet::new();
        let mut cursor = Some(owner_init);
        while let Some(owner) = cursor {
            if !seen.insert(owner.clone()) {
                break;
            }
            if let Some(l) = &lang {
                comp_langs
                    .entry(owner.clone())
                    .or_default()
                    .insert(l.clone());
            } else {
                unknown_langs.insert(owner.clone());
            }
            cursor = parents.get(&owner).and_then(Clone::clone);
        }
    }
    ComponentRollups {
        comp_parts,
        unknown_parts,
        comp_langs,
        unknown_langs,
    }
}

fn push_part_element(
    part: &Map<String, Value>,
    modules: &[&Map<String, Value>],
    ctx: &mut BuiltGraphContext,
) -> Result<(), String> {
    let key_id = text_or(part.get("id"), "");
    let title = text_or(part.get("title"), "");
    let mut langs = BTreeSet::new();
    let mut has_files = false;
    let mut any_unknown_lang = false;
    for m in modules {
        if m.get("part").and_then(Value::as_str) == Some(key_id.as_str()) {
            has_files = true;
            match opt_text(m.get("language")) {
                Some(l) if !l.is_empty() => {
                    langs.insert(l);
                }
                _ => any_unknown_lang = true,
            }
        }
    }
    let unknown = !has_files || any_unknown_lang;
    let langs_vec: Vec<String> = langs.into_iter().collect();
    let single_lang = (langs_vec.len() == 1 && !unknown).then(|| langs_vec[0].clone());
    let mut body = (*part).clone();
    body.insert(
        "languages".to_owned(),
        Value::Array(langs_vec.into_iter().map(Value::String).collect()),
    );
    body.insert("language_unknown".to_owned(), Value::Bool(unknown));
    body.insert(
        "language".to_owned(),
        single_lang.map_or(Value::Null, Value::String),
    );
    let el_id = record_key("part", &key_id, None)?;
    push_element(ctx, &el_id, &title, "part", "system", None, body)
}

fn push_component_element(
    comp: &Map<String, Value>,
    part_ids: &BTreeSet<String>,
    rollups: &ComponentRollups,
    interfaces: &BTreeMap<String, Value>,
    ctx: &mut BuiltGraphContext,
) -> Result<(), String> {
    let key = text_or(comp.get("id"), "");
    let name = text_or(comp.get("name"), "");
    let owners = rollups.comp_parts.get(&key);
    let mut part = comp.get("part").and_then(Value::as_str).map(str::to_owned);
    if !comp.contains_key("part")
        && owners.is_some_and(|s| s.len() == 1)
        && !rollups.unknown_parts.contains(&key)
    {
        part = owners.and_then(|s| s.iter().next().cloned());
    }
    let parent_comp = opt_text(comp.get("parent"))
        .filter(|s| !s.is_empty())
        .map(|p| record_key("component", &p, None))
        .transpose()?;
    let assigned_part = part.filter(|p| part_ids.contains(p));
    let parent = match (parent_comp, &assigned_part) {
        (Some(p), _) => p,
        (None, Some(ap)) => record_key("part", ap, None)?,
        (None, None) => "system".to_owned(),
    };
    let langs: Vec<String> = rollups
        .comp_langs
        .get(&key)
        .map(|s| s.iter().cloned().collect())
        .unwrap_or_default();
    let lang_unknown = rollups.unknown_langs.contains(&key) || langs.is_empty();
    let single_lang =
        (langs.len() == 1 && !rollups.unknown_langs.contains(&key)).then(|| langs[0].clone());

    let mut body = (*comp).clone();
    if let Some(metric) = interfaces.get(&key) {
        body.insert("declared_interfaces".to_owned(), metric.clone());
    }
    body.insert(
        "language".to_owned(),
        single_lang.map_or(Value::Null, Value::String),
    );
    body.insert(
        "languages".to_owned(),
        Value::Array(langs.into_iter().map(Value::String).collect()),
    );
    body.insert("language_unknown".to_owned(), Value::Bool(lang_unknown));
    body.insert(
        "part_ownership".to_owned(),
        Value::String(
            if assigned_part.is_some() {
                "assigned"
            } else {
                "unknown"
            }
            .to_owned(),
        ),
    );
    let candidates: Vec<Value> = owners
        .map(|s| s.iter().cloned().map(Value::String).collect())
        .unwrap_or_default();
    body.insert("part_candidates".to_owned(), Value::Array(candidates));

    let el_id = record_key("component", &key, None)?;
    push_element(ctx, &el_id, &name, "component", &parent, None, body)
}

fn declared_interface_metrics(topology: &Map<String, Value>) -> BTreeMap<String, Value> {
    let mut map = BTreeMap::new();
    let Some(docs) = topology.get("documents").and_then(Value::as_object) else {
        return map;
    };
    for node in docs.values().filter_map(Value::as_object) {
        let Some(cid) = node.get("id").and_then(Value::as_str) else {
            continue;
        };
        let count = node
            .get("provides")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        map.insert(
            cid.to_owned(),
            metric_hint(count as i64, 5, None, 10, false),
        );
    }
    map
}
