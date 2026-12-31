// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Deduplicated `source_file` / `location` indexing, key encoding, and `origin_locations` resolution.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use archkeel_facts::envelope::Evidence;
use archkeel_facts::identity::sha256_hex;
use archkeel_store::{LocationRow, SourceFileRow};
use serde::Serialize;
use serde_json::{json, Map, Value};

type PendingLocation = (i64, String, i64, i64, Option<i64>, Option<i64>);

pub(crate) enum EvidenceLocations<'a> {
    Json(Option<&'a Map<String, Value>>),
    Facts(BTreeMap<&'a str, &'a Evidence>),
}

impl EvidenceLocations<'_> {
    pub(crate) fn coords(&self, id: &str) -> Option<(String, i64, Option<i64>, Option<i64>)> {
        match self {
            Self::Json(locs) => extract_site_coords((*locs)?.get(id)),
            Self::Facts(locs) => {
                let ev = locs.get(id)?;
                (ev.line > 0)
                    .then(|| (ev.file.clone(), ev.line, Some(ev.end_line), Some(ev.column)))
            }
        }
    }

    pub(crate) fn object(&self, id: &str) -> Option<Map<String, Value>> {
        match self {
            Self::Json(locs) => (*locs)?.get(id)?.as_object().cloned(),
            Self::Facts(locs) => {
                let ev = locs.get(id)?;
                Some(Map::from_iter([
                    ("evidence_id".to_owned(), json!(ev.id)),
                    ("path".to_owned(), json!(ev.file)),
                    ("line".to_owned(), json!(ev.line.max(0))),
                    ("end_line".to_owned(), json!(ev.end_line)),
                    ("column".to_owned(), json!(ev.column)),
                ]))
            }
        }
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum LocationKey {
    Line(i64, i64),
    Site(i64, i64, Option<i64>, Option<i64>),
}

/// File and location numbers belong to one Base or Code store build.
pub(crate) struct LocationIndex {
    file_digests: BTreeMap<String, String>,
    files: BTreeMap<String, i64>,
    file_rows: Vec<SourceFileRow>,
    locations: BTreeMap<LocationKey, usize>,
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

    // Only a complete, matching line row cannot acquire other coordinates later.
    pub(crate) fn register_location(
        &mut self,
        path: &str,
        line: i64,
        end_line: Option<i64>,
        col: Option<i64>,
    ) -> (i64, String, bool) {
        let file = self.register_file(path, None, None);
        let key = LocationKey::Line(file, line);
        let complete = end_line.is_some() && col.is_some();
        if let Some((id, reference, _, _, end, column)) = self
            .locations
            .get(&key)
            .and_then(|i| self.location_rows.get_mut(*i))
        {
            *end = end.or(end_line);
            *column = column.or(col);
            let exact = complete && *end == end_line && *column == col;
            return (*id, reference.clone(), exact);
        }
        let reference = location_reference(path, line);
        self.locations.insert(key, self.location_rows.len());
        let id = self.append_location(reference.clone(), file, line, end_line, col);
        (id, reference, complete)
    }

    // Definitions and relation evidence can have different spans on the same line.
    pub(super) fn register_site(
        &mut self,
        path: &str,
        line: i64,
        end_line: Option<i64>,
        col: Option<i64>,
    ) -> Result<i64, String> {
        let file = self.register_file(path, None, None);
        let key = LocationKey::Site(file, line, end_line, col);
        if let Some((id, ..)) = self
            .locations
            .get(&key)
            .and_then(|i| self.location_rows.get(*i))
        {
            return Ok(*id);
        }
        let position = serde_json::to_vec(&(path, line, end_line, col))
            .map_err(|why| format!("cannot encode the location of {path}: {why}"))?;
        self.locations.insert(key, self.location_rows.len());
        Ok(self.append_location(sha256_hex(&position), file, line, end_line, col))
    }

    fn append_location(
        &mut self,
        ref_id: String,
        file_id: i64,
        line: i64,
        end_line: Option<i64>,
        col: Option<i64>,
    ) -> i64 {
        let loc_id = i64::try_from(self.location_rows.len() + 1).unwrap_or(i64::MAX);
        self.location_rows
            .push((loc_id, ref_id, file_id, line, end_line, col));
        loc_id
    }

    // Window evidence names a specific span. Two IDs on one line can have different columns.
    pub(crate) fn register_window_evidence(
        &mut self,
        windows: &Map<String, Value>,
        locations: &Map<String, Value>,
    ) {
        let ids: std::collections::BTreeSet<_> = windows
            .values()
            .filter_map(Value::as_array)
            .flatten()
            .filter_map(|window| window.get("evidence")?.as_array())
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        for id in ids {
            if let Some((path, line, end, col)) = extract_site_coords(locations.get(id)) {
                let file = self.register_file(&path, None, None);
                self.append_location(id.to_owned(), file, line, end, col);
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn same_line_sites_keep_their_own_coordinates_in_either_order() -> Result<(), String> {
        let path = "src/größe.rs";
        let positions = [
            (None, Some(4)),
            (None, Some(9)),
            (Some(2), Some(4)),
            (None, None),
        ];
        let mut first = LocationIndex::new(BTreeMap::new());
        let mut second = LocationIndex::new(BTreeMap::new());
        second.register_file("first.rs", None, None);
        let (line_id, line, exact) = second.register_location(path, 1, None, None);
        assert!(!exact);
        positions.into_iter().rev().try_for_each(|(end, col)| {
            assert_ne!(second.register_site(path, 1, end, col)?, line_id);
            Ok::<_, String>(())
        })?;
        positions.into_iter().try_for_each(|(end, col)| {
            let site = first.register_site(path, 1, end, col)?;
            assert_eq!(first.register_site(path, 1, end, col)?, site);
            Ok::<_, String>(())
        })?;
        assert_eq!(
            second.register_location(path, 1, Some(8), Some(3)),
            (line_id, line.clone(), true)
        );
        assert_eq!(line, location_reference(path, 1));
        let (_, rows) = first.into_rows();
        let (_, reversed) = second.into_rows();
        assert_eq!(
            (rows.len(), reversed.len()),
            (positions.len(), positions.len() + 1)
        );
        assert_eq!((reversed[0].end_line, reversed[0].col), (Some(8), Some(3)));
        for ((row, other), (end, col)) in rows.iter().zip(reversed.iter().rev()).zip(positions) {
            assert_eq!(
                ((row.end_line, row.col), &row.ref_id),
                ((end, col), &other.ref_id)
            );
            assert_ne!(row.ref_id, line);
            assert_eq!(
                row.ref_id,
                sha256_hex(json!([path, 1, end, col]).to_string().as_bytes())
            );
        }
        Ok(())
    }

    #[test]
    fn window_references_preserve_distinct_spans_and_skip_missing_evidence(
    ) -> Result<(), &'static str> {
        let mut index = LocationIndex::new(BTreeMap::new());
        let windows = json!({"rule": [
            {"evidence": ["a", "b"]},
            {"evidence": ["a", "missing"], "file": "other", "line": 2}
        ]});
        let locations = json!({
            "a": {"path": "app.rs", "line": 1, "column": 4},
            "b": {"path": "app.rs", "line": 1, "column": 9}
        });
        index.register_window_evidence(
            windows.as_object().ok_or("expected an object")?,
            locations.as_object().ok_or("expected an object")?,
        );
        index.register_location("app.rs", 1, None, None);
        let (files, rows) = index.into_rows();
        assert_eq!(files.len(), 1);
        assert_eq!(rows.len(), 3);
        assert_eq!((rows[0].ref_id.as_str(), rows[0].col), ("a", Some(4)));
        assert_eq!((rows[1].ref_id.as_str(), rows[1].col), ("b", Some(9)));
        assert_eq!(rows[2].ref_id, location_reference("app.rs", 1));
        Ok(())
    }
}
