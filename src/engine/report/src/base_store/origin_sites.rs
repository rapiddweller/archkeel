// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Join topology previews to their original evidence before assigning store locations.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::location_index::extract_site_coords;
use crate::location::Location;

pub(crate) struct EvidenceSite {
    pub(crate) path: String,
    pub(crate) line: i64,
    pub(crate) end_line: Option<i64>,
    pub(crate) col: Option<i64>,
    pub(crate) role: Option<String>,
    pub(crate) part: Option<String>,
    pub(crate) evidence_id: Option<String>,
}

/// The sites of written evidence IDs that name a real line.
pub(crate) fn evidence_sites<'a>(
    ids: impl IntoIterator<Item = (&'a str, Option<&'static str>)>,
    part: Option<&str>,
    locations: &BTreeMap<String, Location>,
) -> Vec<EvidenceSite> {
    ids.into_iter()
        .filter_map(|(id, role)| {
            let place = locations.get(id).filter(|place| place.line >= 1)?;
            Some(EvidenceSite {
                path: place.path.clone(),
                line: place.line,
                end_line: place.end_line,
                col: place.column,
                role: role.map(str::to_owned),
                part: part.map(str::to_owned),
                evidence_id: Some(id.to_owned()),
            })
        })
        .collect()
}

pub(super) fn resolve_origin_sites(
    row: &Map<String, Value>,
    mut refs: Vec<EvidenceSite>,
    locations: &Map<String, Value>,
    parts: Option<&BTreeSet<String>>,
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

    let scan = scan_origins(origin_rows);
    let row_part = row.get("part").and_then(Value::as_str);
    let mut origins: BTreeMap<(Option<String>, String), EvidenceSite> = BTreeMap::new();

    for origin in origin_rows {
        let Some(obj) = origin.as_object() else {
            incomplete = true;
            continue;
        };
        if !add_origin_evidence(obj, row_part, parts, &scan, locations, &mut origins) {
            incomplete = true;
        }
    }

    // The topology preview has a line and ID. Only its original has the full span.
    let found: BTreeSet<_> = origins
        .values()
        .map(|s| (s.evidence_id.as_deref(), s.path.as_str(), s.line))
        .collect();
    refs.retain(|item| {
        let ev_ok = item.evidence_id.as_deref().is_none_or(|ev_id| {
            !scan.uncertain.contains(ev_id)
                && scan
                    .evidence_parts
                    .get(ev_id)
                    .is_none_or(|ps| ps.len() <= 1)
        });
        ev_ok && !found.contains(&(item.evidence_id.as_deref(), item.path.as_str(), item.line))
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

struct OriginScan {
    fact_counts: BTreeMap<String, usize>,
    evidence_parts: BTreeMap<String, BTreeSet<Option<String>>>,
    uncertain: BTreeSet<String>,
}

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
    OriginScan {
        fact_counts,
        evidence_parts,
        uncertain,
    }
}

fn add_origin_evidence(
    obj: &Map<String, Value>,
    row_part: Option<&str>,
    parts: Option<&BTreeSet<String>>,
    scan: &OriginScan,
    locations: &Map<String, Value>,
    origins: &mut BTreeMap<(Option<String>, String), EvidenceSite>,
) -> bool {
    let Some(fid) = obj
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    else {
        return false;
    };
    if scan.fact_counts.get(fid) != Some(&1) {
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
        if scan.uncertain.contains(ev_id)
            || scan
                .evidence_parts
                .get(ev_id)
                .is_none_or(|ps| ps.len() != 1)
        {
            ok = false;
            continue;
        }
        let Some((path, line, end_line, col)) = extract_site_coords(locations.get(ev_id)) else {
            ok = false;
            continue;
        };
        origins.insert(
            (part.map(str::to_owned), ev_id.to_owned()),
            EvidenceSite {
                path,
                line,
                end_line,
                col,
                role: None,
                part: part.map(str::to_owned),
                evidence_id: Some(ev_id.to_owned()),
            },
        );
    }
    ok
}
