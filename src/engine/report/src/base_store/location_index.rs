// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Deduplicated `source_file` / `location` indexing, key encoding, and `origin_locations` resolution.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use archkeel_facts::identity::sha256_hex;
use archkeel_store::{LocationRow, SourceFileRow};
use serde::Serialize;
use serde_json::{Map, Value};

type PendingLocation = (i64, String, i64, i64, Option<i64>, Option<i64>);

/// Deduplicated source files and `(path, line)` locations for one Base-layer build.
pub(crate) struct LocationIndex {
    file_digests: BTreeMap<String, String>,
    files: BTreeMap<String, i64>,
    file_rows: Vec<SourceFileRow>,
    locations: BTreeMap<(String, i64), (i64, String)>,
    location_rows: Vec<PendingLocation>,
}

impl LocationIndex {
    pub(crate) fn new(file_digests: BTreeMap<String, String>) -> Self {
        Self {
            file_digests,
            files: BTreeMap::new(),
            file_rows: Vec::new(),
            locations: BTreeMap::new(),
            location_rows: Vec::new(),
        }
    }

    pub(crate) fn record_assessed_digest(&mut self, path: &str, digest: &str) {
        if is_sha256_hex(digest) {
            self.file_digests
                .entry(path.to_owned())
                .or_insert_with(|| digest.to_owned());
        }
    }

    pub(crate) fn register_file(
        &mut self,
        path: &str,
        status: Option<String>,
        reason: Option<String>,
    ) -> i64 {
        if let Some(&id) = self.files.get(path) {
            return id;
        }
        let id = i64::try_from(self.file_rows.len() + 1).unwrap_or(i64::MAX);
        let digest = self
            .file_digests
            .get(path)
            .filter(|d| is_sha256_hex(d))
            .cloned();
        self.files.insert(path.to_owned(), id);
        self.file_rows.push(SourceFileRow {
            file_id: id,
            path: path.to_owned(),
            digest,
            status,
            reason,
        });
        id
    }

    pub(crate) fn register_location(
        &mut self,
        path: &str,
        line: i64,
        end_line: Option<i64>,
        col: Option<i64>,
    ) -> (i64, String) {
        let key = (path.to_owned(), line);
        if let Some((loc_id, ref_id)) = self.locations.get(&key).cloned() {
            if let Some(row) = usize::try_from(loc_id - 1)
                .ok()
                .and_then(|idx| self.location_rows.get_mut(idx))
            {
                row.4 = row.4.or(end_line);
                row.5 = row.5.or(col);
            }
            return (loc_id, ref_id);
        }
        let file_id = self.register_file(path, None, None);
        let loc_id = i64::try_from(self.location_rows.len() + 1).unwrap_or(i64::MAX);
        let ref_id = location_reference(path, line);
        self.locations.insert(key, (loc_id, ref_id.clone()));
        self.location_rows
            .push((loc_id, ref_id.clone(), file_id, line, end_line, col));
        (loc_id, ref_id)
    }

    pub(crate) fn into_rows(self) -> (Vec<SourceFileRow>, Vec<LocationRow>) {
        let locs = self
            .location_rows
            .into_iter()
            .map(
                |(loc_id, ref_id, file_id, line, end_line, col)| LocationRow {
                    loc_id,
                    ref_id,
                    file_id,
                    line,
                    end_line,
                    col,
                },
            )
            .collect();
        (self.file_rows, locs)
    }
}

/// Deterministic SHA-256 reference matching Python `json.dumps([path, line])` (`ensure_ascii=True`).
pub(crate) fn location_reference(path: &str, line: i64) -> String {
    let encoded_path = python_json_string(path);
    let payload = format!("[{encoded_path}, {line}]");
    sha256_hex(payload.as_bytes())
}

fn python_json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c if c.is_ascii() => out.push(c),
            c => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
        }
    }
    out.push('"');
    out
}

pub(crate) fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Compact JSON matching Python `json.dumps(value, separators=(',', ':'))`.
pub(crate) fn compact_json<T: Serialize + ?Sized>(value: &T) -> Result<String, String> {
    serde_json::to_string(value).map_err(|err| err.to_string())
}

#[derive(Clone, Copy)]
struct JsonStyle {
    sorted: bool,
    item_sep: &'static str,
    kv_sep: &'static str,
}

const PYTHON_SPACED: JsonStyle = JsonStyle {
    sorted: false,
    item_sep: ", ",
    kv_sep: ": ",
};

const CANONICAL_COMPACT: JsonStyle = JsonStyle {
    sorted: true,
    item_sep: ",",
    kv_sep: ":",
};

/// Byte length matching Python default `json.dumps(value).encode()` (`", "` and `": "`, `ensure_ascii=True`).
pub(crate) fn python_spaced_json_len(values: &[Value]) -> usize {
    let mut out = String::from("[");
    for (i, item) in values.iter().enumerate() {
        if i > 0 {
            out.push_str(PYTHON_SPACED.item_sep);
        }
        write_json_value(item, PYTHON_SPACED, &mut out);
    }
    out.push(']');
    out.len()
}

/// Canonical JSON matching Python `json.dumps(obj, sort_keys=True, ensure_ascii=True, separators=(',', ':'))`.
pub(crate) fn canonical_map_json(map: &Map<String, Value>) -> String {
    let mut out = String::new();
    write_json_object(map, CANONICAL_COMPACT, &mut out);
    out
}

fn write_json_value(val: &Value, style: JsonStyle, out: &mut String) {
    match val {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => out.push_str(&python_json_string(s)),
        Value::Array(arr) => {
            out.push('[');
            for (i, item) in arr.iter().enumerate() {
                if i > 0 {
                    out.push_str(style.item_sep);
                }
                write_json_value(item, style, out);
            }
            out.push(']');
        }
        Value::Object(obj) => write_json_object(obj, style, out),
    }
}

fn write_json_object(obj: &Map<String, Value>, style: JsonStyle, out: &mut String) {
    let mut entries: Vec<(&str, &Value)> = obj.iter().map(|(k, v)| (k.as_str(), v)).collect();
    if style.sorted {
        entries.sort_by(|a, b| a.0.cmp(b.0));
    }
    out.push('{');
    for (i, (k, v)) in entries.into_iter().enumerate() {
        if i > 0 {
            out.push_str(style.item_sep);
        }
        out.push_str(&python_json_string(k));
        out.push_str(style.kv_sep);
        write_json_value(v, style, out);
    }
    out.push('}');
}

/// Element/relation key matching Python `record_key`.
pub(crate) fn record_key(domain: &str, value: &str, part: Option<&str>) -> Result<String, String> {
    match part {
        Some(p) => {
            if p.is_empty() {
                return Err("invalid element or relation part".to_owned());
            }
            let pair = compact_json(&[p, value])?;
            Ok(format!("{domain}@{pair}"))
        }
        None => Ok(format!("{domain}:{value}")),
    }
}

pub(crate) fn text_or(val: Option<&Value>, fallback: &str) -> String {
    val.and_then(Value::as_str).unwrap_or(fallback).to_owned()
}

pub(crate) fn opt_text(val: Option<&Value>) -> Option<String> {
    val.and_then(Value::as_str).map(str::to_owned)
}

pub(crate) fn array_objs(val: Option<&Value>) -> Vec<&Map<String, Value>> {
    val.and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_object).collect())
        .unwrap_or_default()
}

#[derive(Clone, Debug)]
pub(crate) struct EvidenceSite {
    pub(crate) loc_id: i64,
    pub(crate) ref_id: String,
    pub(crate) path: String,
    pub(crate) line: i64,
    pub(crate) role: Option<String>,
    pub(crate) part: Option<String>,
    pub(crate) evidence_id: Option<String>,
}

/// Resolve and deduplicate explicit origin evidence matching Python `origin_locations`.
pub(crate) fn resolve_origin_sites(
    row: &Map<String, Value>,
    mut refs: Vec<EvidenceSite>,
    locations: &Map<String, Value>,
    parts: Option<&BTreeSet<String>>,
    index: &mut LocationIndex,
) -> (Vec<EvidenceSite>, bool) {
    if !row.contains_key("origin_facts") && !row.contains_key("origin_facts_complete") {
        return (refs, false);
    }
    let complete = row.get("origin_facts_complete").and_then(Value::as_bool) == Some(true);
    let mut incomplete = !matches!(row.get("origin_facts_complete"), Some(Value::Bool(_)));
    let origin_rows = match row.get("origin_facts").and_then(Value::as_array) {
        Some(items) => items.as_slice(),
        None => {
            incomplete = true;
            &[]
        }
    };

    let (fact_counts, evidence_parts, uncertain_evidence) = scan_origins(origin_rows);
    let row_part = row.get("part").and_then(Value::as_str);
    let mut origins: BTreeMap<(Option<String>, String), EvidenceSite> = BTreeMap::new();

    for origin in origin_rows {
        let Some(obj) = origin.as_object() else {
            incomplete = true;
            continue;
        };
        if !add_origin_evidence(
            obj,
            row_part,
            parts,
            &fact_counts,
            &evidence_parts,
            &uncertain_evidence,
            locations,
            index,
            &mut origins,
        ) {
            incomplete = true;
        }
    }

    let found: BTreeSet<(Option<String>, String)> = origins
        .values()
        .map(|s| (s.evidence_id.clone(), s.ref_id.clone()))
        .collect();
    refs.retain(|item| {
        let ev_ok = item.evidence_id.as_deref().is_none_or(|ev_id| {
            !uncertain_evidence.contains(ev_id)
                && evidence_parts.get(ev_id).is_none_or(|ps| ps.len() <= 1)
        });
        ev_ok && !found.contains(&(item.evidence_id.clone(), item.ref_id.clone()))
    });
    refs.extend(origins.into_values());
    refs.sort_by(|a, b| {
        a.path
            .cmp(&b.path)
            .then_with(|| a.line.cmp(&b.line))
            .then_with(|| {
                a.part
                    .as_deref()
                    .unwrap_or("")
                    .cmp(b.part.as_deref().unwrap_or(""))
            })
    });
    (refs, incomplete || !complete)
}

pub(crate) type OriginScan = (
    BTreeMap<String, usize>,
    BTreeMap<String, BTreeSet<Option<String>>>,
    BTreeSet<String>,
);

fn scan_origins(origin_rows: &[Value]) -> OriginScan {
    let mut fact_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut evidence_parts: BTreeMap<String, BTreeSet<Option<String>>> = BTreeMap::new();
    for obj in origin_rows.iter().filter_map(Value::as_object) {
        if let Some(fid) = obj
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            *fact_counts.entry(fid.to_owned()).or_insert(0) += 1;
        }
        let part_opt = match obj.get("part") {
            None | Some(Value::Null) => Some(None),
            Some(Value::String(s)) => Some(Some(s.clone())),
            Some(_) => None,
        };
        if let (Some(part), Some(ev_ids)) =
            (part_opt, obj.get("evidence_ids").and_then(Value::as_array))
        {
            for ev in ev_ids
                .iter()
                .filter_map(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                evidence_parts
                    .entry(ev.to_owned())
                    .or_default()
                    .insert(part.clone());
            }
        }
    }
    let mut uncertain: BTreeSet<String> = BTreeSet::new();
    for obj in origin_rows.iter().filter_map(Value::as_object) {
        let fid_ok = obj
            .get("id")
            .and_then(Value::as_str)
            .is_some_and(|fid| fact_counts.get(fid) == Some(&1));
        if fid_ok {
            continue;
        }
        if let Some(ev_ids) = obj.get("evidence_ids").and_then(Value::as_array) {
            uncertain.extend(ev_ids.iter().filter_map(Value::as_str).map(str::to_owned));
        }
    }
    (fact_counts, evidence_parts, uncertain)
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal deduplication helper matching origin.py"
)]
fn add_origin_evidence(
    obj: &Map<String, Value>,
    row_part: Option<&str>,
    parts: Option<&BTreeSet<String>>,
    fact_counts: &BTreeMap<String, usize>,
    evidence_parts: &BTreeMap<String, BTreeSet<Option<String>>>,
    uncertain: &BTreeSet<String>,
    locations: &Map<String, Value>,
    index: &mut LocationIndex,
    origins: &mut BTreeMap<(Option<String>, String), EvidenceSite>,
) -> bool {
    let Some(fid) = obj
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    else {
        return false;
    };
    if fact_counts.get(fid) != Some(&1) {
        return false;
    }
    let part = match obj.get("part") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.as_str()),
        Some(_) => return false,
    };
    let part_in_scope = match (parts, part) {
        (None, None) => true,
        (None, Some(_)) => false,
        (Some(set), Some(p)) => set.contains(p),
        (Some(_), None) => false,
    };
    if !part_in_scope || row_part.is_some_and(|rp| Some(rp) != part) {
        return false;
    }
    let Some(ev_ids) = obj
        .get("evidence_ids")
        .and_then(Value::as_array)
        .filter(|v| !v.is_empty())
    else {
        return false;
    };
    let mut ok = true;
    for item in ev_ids {
        let Some(ev_id) = item.as_str().filter(|s| !s.trim().is_empty()) else {
            ok = false;
            continue;
        };
        if uncertain.contains(ev_id) || evidence_parts.get(ev_id).is_none_or(|ps| ps.len() != 1) {
            ok = false;
            continue;
        }
        let Some((path, line, end_line, col)) = extract_site_coords(locations.get(ev_id)) else {
            ok = false;
            continue;
        };
        let (loc_id, ref_id) = index.register_location(&path, line, end_line, col);
        origins.insert(
            (part.map(str::to_owned), ev_id.to_owned()),
            EvidenceSite {
                loc_id,
                ref_id,
                path,
                line,
                role: None,
                part: part.map(str::to_owned),
                evidence_id: Some(ev_id.to_owned()),
            },
        );
    }
    ok
}

pub(crate) fn extract_site_coords(
    value: Option<&Value>,
) -> Option<(String, i64, Option<i64>, Option<i64>)> {
    let obj = value?.as_object()?;
    let path = obj.get("path")?.as_str()?;
    let line = obj.get("line")?.as_i64()?;
    if line < 1 {
        return None;
    }
    let end_line = obj.get("end_line").and_then(Value::as_i64);
    let col = obj
        .get("column")
        .or_else(|| obj.get("col"))
        .and_then(Value::as_i64);
    Some((path.to_owned(), line, end_line, col))
}
