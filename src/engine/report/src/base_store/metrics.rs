// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Line counts, module measures, and metric hints for Base element rows.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_store::{ElementRow, STRIPPED_BODY_FIELDS};
use serde_json::{json, Map, Value};

pub(crate) use super::location_index::array_objs;
use super::location_index::{opt_text, record_key, text_or, LocationIndex};
use crate::explorer::FileReference;

pub(crate) type MeasureMap = BTreeMap<(String, String), Map<String, Value>>;
pub(crate) type FileFields = (Vec<(String, Value)>, Option<i64>);

pub(crate) struct BuiltGraphContext {
    pub(crate) elements: Vec<ElementRow>,
    pub(crate) elem_meta: BTreeMap<String, (String, String)>,
    pub(crate) elem_index_by_id_path: BTreeMap<(String, String), usize>,
    pub(crate) module_fact_ids: BTreeMap<String, Option<String>>,
}

/// What a record says about the file of its module.
#[derive(Clone, Copy, Default)]
pub(crate) enum SourceFile<'a> {
    /// No file is named, so the module name alone decides.
    #[default]
    Unconstrained,
    /// The record names a file that cannot prove the module.
    Unmatched,
    Observed(&'a str),
}

impl<'a> SourceFile<'a> {
    pub(crate) fn of(file: Option<&'a FileReference>) -> Self {
        match file {
            None => Self::Unconstrained,
            Some(FileReference::Observed { id }) => Self::Observed(id.as_str()),
            Some(FileReference::NotObserved | FileReference::Ambiguous) => Self::Unmatched,
        }
    }

    pub(crate) fn of_value(file: Option<&'a Value>) -> Self {
        let Some(file) = file.filter(|v| !v.is_null()) else {
            return Self::Unconstrained;
        };
        file.as_object()
            .filter(|obj| obj.get("kind").and_then(Value::as_str) == Some("observed"))
            .and_then(|obj| obj.get("id").and_then(Value::as_str))
            .map_or(Self::Unmatched, Self::Observed)
    }
}

pub(crate) fn resolve_module_endpoint(
    name: &str,
    part: Option<&str>,
    file: Option<&Value>,
    module_fact_ids: &BTreeMap<String, Option<String>>,
) -> Result<Option<String>, String> {
    resolve_observed_module(name, part, SourceFile::of_value(file), module_fact_ids)
}

pub(crate) fn resolve_observed_module(
    name: &str,
    part: Option<&str>,
    file: SourceFile<'_>,
    module_fact_ids: &BTreeMap<String, Option<String>>,
) -> Result<Option<String>, String> {
    if name.is_empty() {
        return Ok(None);
    }
    let key = record_key("module", name, part)?;
    let proven = match file {
        SourceFile::Unconstrained => true,
        SourceFile::Unmatched => false,
        SourceFile::Observed(id) => {
            module_fact_ids.get(&key).and_then(Option::as_deref) == Some(id)
        }
    };
    Ok(proven.then_some(key))
}

pub(crate) fn push_element(
    ctx: &mut BuiltGraphContext,
    id: &str,
    name: &str,
    kind: &str,
    parent: &str,
    source_loc_id: Option<i64>,
    mut body: Map<String, Value>,
) -> Result<(), String> {
    let part = opt_text(body.get("part"));
    let language = opt_text(body.get("language"));
    let path = opt_text(body.get("path"));
    let fact_id = opt_text(body.get("fact_id"));
    let body_end_line = body.get("body_end_line").and_then(Value::as_i64);
    let is_test = body.get("is_test").and_then(Value::as_bool);
    let layer = opt_text(body.get("layer"));
    let ownership = opt_text(body.get("ownership"));

    for field in STRIPPED_BODY_FIELDS
        .iter()
        .chain(["name", "parent", "qualified_name", "part", "language"].iter())
    {
        body.remove(*field);
    }
    body.retain(|key, value| {
        !value.is_null()
            || matches!(
                key.as_str(),
                "annotation"
                    | "returns"
                    | "method_kind"
                    | "accessor_kind"
                    | "property_operation"
                    | "layer"
            )
    });

    let idx = ctx.elements.len();
    ctx.elem_meta
        .insert(id.to_owned(), (name.to_owned(), parent.to_owned()));
    if let Some(p) = &path {
        ctx.elem_index_by_id_path
            .insert((id.to_owned(), p.clone()), idx);
    }
    ctx.elements.push(ElementRow {
        id: id.to_owned(),
        name: name.to_owned(),
        kind: kind.to_owned(),
        parent: parent.to_owned(),
        part,
        language,
        path,
        fact_id,
        source_loc_id,
        body_end_line,
        is_test,
        layer,
        ownership,
        body: serde_json::to_string(&body).map_err(|e| e.to_string())?,
    });
    Ok(())
}

pub(crate) fn line_counts(topology: &Map<String, Value>) -> BTreeMap<String, i64> {
    let mut counts: BTreeMap<String, i64> = BTreeMap::new();
    let mut unavailable: BTreeSet<String> = BTreeSet::new();

    for part in array_objs(topology.get("explorer")) {
        for file in array_objs(part.get("files")) {
            if let (Some(path), Some(val)) = (
                file.get("path").and_then(Value::as_str),
                file.get("physical_lines"),
            ) {
                observe_line(path, val, &mut counts, &mut unavailable);
            }
        }
    }
    collect_file_size_lines(topology, &mut counts, &mut unavailable);
    for path in unavailable {
        counts.remove(&path);
    }
    counts
}

fn collect_file_size_lines(
    topology: &Map<String, Value>,
    counts: &mut BTreeMap<String, i64>,
    unavailable: &mut BTreeSet<String>,
) {
    let Some(fsizes) = topology.get("file_sizes").and_then(Value::as_object) else {
        return;
    };
    for sel in fsizes.values().filter_map(Value::as_object) {
        if let Some(unr) = sel.get("unreadable").and_then(Value::as_array) {
            unavailable.extend(unr.iter().filter_map(Value::as_str).map(str::to_owned));
        }
        if let Some(lines) = sel.get("lines").and_then(Value::as_object) {
            for (path, val) in lines {
                observe_line(path, val, counts, unavailable);
            }
        }
    }
}

fn observe_line(
    path: &str,
    val: &Value,
    counts: &mut BTreeMap<String, i64>,
    unavailable: &mut BTreeSet<String>,
) {
    match val.as_i64().filter(|&n| n >= 0) {
        Some(n) => {
            let prev = *counts.entry(path.to_owned()).or_insert(n);
            if prev != n {
                unavailable.insert(path.to_owned());
            }
        }
        None => {
            unavailable.insert(path.to_owned());
        }
    }
}

pub(crate) fn measure_map(topology: &Map<String, Value>) -> Result<MeasureMap, String> {
    let mut map = BTreeMap::new();
    for part in array_objs(topology.get("explorer")) {
        let scope = opt_text(part.get("part"));
        for row in array_objs(part.get("measures")) {
            let mod_name = text_or(row.get("module"), "");
            let file = text_or(row.get("file"), "");
            let key = record_key("module", &mod_name, scope.as_deref())?;
            map.insert((key, file), (*row).clone());
        }
    }
    Ok(map)
}

pub(crate) fn file_fields(
    key: &str,
    path: &str,
    measures: &MeasureMap,
    lines: &BTreeMap<String, i64>,
    index: &mut LocationIndex,
) -> Result<FileFields, String> {
    let (loc_id, ref_id) = index.register_location(path, 1, None, None);
    let mut fields = vec![("source".to_owned(), Value::String(ref_id))];
    if let Some(m) = measures.get(&(key.to_owned(), path.to_owned())) {
        for name in [
            "calls_total",
            "typing_positions",
            "untyped_private_accesses",
        ] {
            let val = m
                .get(name)
                .and_then(Value::as_i64)
                .filter(|&v| v >= 0)
                .ok_or_else(|| format!("invalid {name} for {path}"))?;
            fields.push((name.to_owned(), Value::Number((val as u64).into())));
        }
    }
    if let Some(&count) = lines.get(path) {
        fields.push((
            "physical_lines".to_owned(),
            metric_hint(count, 301, Some(501), 1001, false),
        ));
    }
    Ok((fields, Some(loc_id)))
}

pub(crate) fn metric_hint(
    count: i64,
    warning: i64,
    high: Option<i64>,
    critical: i64,
    lower_bound: bool,
) -> Value {
    let mut level = if lower_bound { "unknown" } else { "normal" };
    if count >= critical {
        level = "critical";
    } else if high.is_some_and(|h| count >= h) {
        level = "high";
    } else if count >= warning {
        level = "warning";
    }
    json!({
        "count": count,
        "level": level,
        "lower_bound": lower_bound,
    })
}

/// Decode `_x<hex>_` escapes matching Python `delivery/words.py:readable`.
pub(crate) fn readable(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut idx = 0usize;
    while idx < bytes.len() {
        if bytes[idx..].starts_with(b"_x") {
            if let Some((decoded, end)) = decode_escape(bytes, idx + 2) {
                out.push(decoded);
                idx = end;
                continue;
            }
        }
        if let Some(ch) = text[idx..].chars().next() {
            out.push(ch);
            idx += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn decode_escape(bytes: &[u8], start: usize) -> Option<(char, usize)> {
    let mut end = start;
    while end < bytes.len() && end - start < 6 && bytes[end].is_ascii_hexdigit() {
        end += 1;
    }
    if end == start || end >= bytes.len() || bytes[end] != b'_' {
        return None;
    }
    let slice = &bytes[start..end];
    if slice.iter().any(|b| matches!(b, b'A'..=b'F')) {
        return None;
    }
    let hex = std::str::from_utf8(slice).ok()?;
    let code = u32::from_str_radix(hex, 16).ok()?;
    let ch = char::from_u32(code)?;
    let printable = !ch.is_control();
    let ascii_alnum = ch.is_ascii_alphanumeric();
    (printable && !ascii_alnum).then_some((ch, end + 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::explorer::{ExplorerPart, FileReference, Import, ObservedFile, RelationProvenance};

    #[test]
    fn preserves_nullable_signature_fields() {
        let mut ctx = BuiltGraphContext {
            elements: Vec::new(),
            elem_meta: BTreeMap::new(),
            elem_index_by_id_path: BTreeMap::new(),
            module_fact_ids: BTreeMap::new(),
        };
        for (id, body) in [
            ("absent", json!({})),
            (
                "null",
                json!({"annotation": null, "returns": null, "other": null}),
            ),
            ("value", json!({"annotation": "int", "returns": "str"})),
        ] {
            push_element(
                &mut ctx,
                id,
                id,
                "function",
                "module",
                None,
                body.as_object().unwrap().clone(),
            )
            .unwrap();
        }
        let bodies: Vec<Value> = ctx
            .elements
            .iter()
            .map(|row| serde_json::from_str(&row.body).unwrap())
            .collect();
        assert_eq!(bodies[0], json!({}));
        assert_eq!(bodies[1], json!({"annotation": null, "returns": null}));
        assert_eq!(bodies[2], json!({"annotation": "int", "returns": "str"}));
    }
    #[test]
    fn contradictory_file_sizes_leave_physical_lines_unmeasured() {
        let topology = json!({
            "explorer": [{
                "language": "python",
                "files": [
                    {"module": "reader", "path": "reader.py"},
                    {"module": "control", "path": "control.py"}
                ]
            }],
            "file_sizes": {
                "one": {"lines": {"reader.py": 100, "control.py": 100}, "unreadable": []},
                "two": {"lines": {"reader.py": 800, "control.py": 100}, "unreadable": []}
            }
        });
        let mut index = LocationIndex::new(BTreeMap::new());
        let graph = super::super::graph_rows::build_elements(
            topology.as_object().expect("topology"),
            &mut index,
        )
        .expect("project the recorded files");
        let body = |id: &str| -> Value {
            let row = graph
                .elements
                .iter()
                .find(|row| row.id == id)
                .expect("module");
            serde_json::from_str(&row.body).expect("module body")
        };
        assert!(body("module:reader").get("physical_lines").is_none());
        assert_eq!(
            body("module:control")["physical_lines"],
            json!({"count": 100, "level": "normal", "lower_bound": false})
        );
    }

    #[test]
    fn unresolved_and_wrong_file_imports_never_inflate_measured_targets() {
        let import = |id: &str, file: &str, resolution: &'static str, target: &str| Import {
            id: serde_json::from_value(json!(id)).expect("id"),
            provenance: RelationProvenance::Observed,
            evidence_class: "fact",
            source_module: "reader".to_owned(),
            source_file: FileReference::Observed {
                id: serde_json::from_value(json!(file)).expect("file"),
            },
            target_module: target.to_owned(),
            target_file: None,
            symbol: None,
            specifier: None,
            reexport_chain: None,
            route_complete: None,
            published_as: None,
            binding: None,
            inferred_receiver: false,
            resolution,
            reason: None,
            evidence_ids: Vec::new(),
        };
        let topology = json!({
            "coverage": [{"part": null, "states": {"source": "complete"}}],
            "explorer": [{
                "language": "python",
                "files": [{"module": "reader", "path": "reader.py", "id": "R"}],
                "imports": []
            }]
        });

        for (extra, lower_bound, level) in [
            (None, false, "normal"),
            (
                Some(("unresolved", "R", "unresolved", "other")),
                true,
                "unknown",
            ),
            (
                Some(("mismatch", "X", "external", "extra")),
                true,
                "unknown",
            ),
        ] {
            let mut imports: Vec<_> = (0..14)
                .map(|i| import(&format!("site{i}"), "R", "external", &format!("lib{i}")))
                .collect();
            let expected_relations = if extra.is_some() { 15 } else { 14 };
            let mismatched = extra.is_some_and(|(id, ..)| id == "mismatch");
            if let Some((id, file, resolution, target)) = extra {
                imports.push(import(id, file, resolution, target));
            }
            let part = ExplorerPart {
                part: None,
                language: "python",
                files: vec![ObservedFile {
                    id: serde_json::from_value(json!("R")).expect("file"),
                    module: "reader".to_owned(),
                    path: "reader.py".to_owned(),
                    evidence_id: serde_json::from_value(json!("E")).expect("evidence"),
                    physical_lines: None,
                }],
                measures: None,
                symbols: None,
                calls: None,
                imports: Some(imports),
                entry_points: None,
                source_call_candidates: Vec::new(),
            };
            let input = topology.clone();
            let input = input.as_object().expect("topology");
            let mut index = LocationIndex::new(BTreeMap::new());
            let mut graph = super::super::graph_rows::build_elements(input, &mut index)
                .expect("project the recorded file");
            let (relations, _) = super::super::relation_rows::build_relations(
                input,
                std::slice::from_ref(&part),
                &Default::default(),
                &mut graph,
                &mut index,
            )
            .expect("project the import evidence");
            assert_eq!(relations.len(), expected_relations);
            if mismatched {
                let relation = relations
                    .iter()
                    .find(|row| row.fact_id.as_deref() == Some("mismatch"))
                    .expect("record the mismatched import independently");
                assert!(relation.source.is_empty());
            }
            let reader = graph
                .elements
                .iter()
                .find(|row| row.id == "module:reader")
                .expect("reader");
            let body: Value = serde_json::from_str(&reader.body).expect("module body");
            assert_eq!(
                body["import_targets"],
                json!({"count": 14, "level": level, "lower_bound": lower_bound})
            );
        }
    }
}
