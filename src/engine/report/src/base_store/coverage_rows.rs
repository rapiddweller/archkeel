// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Projection of rust indirect calls, collection gaps, coverage parts, sources, and target holds.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_store::{
    BaseTables, CollectionGapRow, CoveragePartRow, RustIndirectCallRow, SourceRow,
    TopologyTargetHoldRow,
};
use serde_json::{Map, Value};

use super::location_index::{compact_json, is_sha256_hex, opt_text, text_or};
use super::window_rows::populate_window_and_premise_tables;

pub(crate) fn populate_windows_and_engineering(
    doc: &Map<String, Value>,
    tables: &mut BaseTables,
) -> Result<(), String> {
    populate_window_and_premise_tables(doc, tables)?;
    populate_rust_indirect_calls(doc, &mut tables.rust_indirect_call)?;
    populate_collection_gaps(doc, &mut tables.collection_gap)?;
    populate_coverage_parts(doc, &mut tables.coverage_part)?;
    populate_topology_target_holds(doc, &mut tables.topology_target_hold)?;
    Ok(())
}

pub(crate) fn populate_sources_and_excluded(
    doc: &Map<String, Value>,
    file_digests: &BTreeMap<String, String>,
    extra_site_digests: &BTreeMap<String, String>,
    config_path: &str,
    tables: &mut BaseTables,
) {
    let has_approvals = doc
        .get("premises")
        .and_then(Value::as_object)
        .and_then(|p| p.get("rules").and_then(Value::as_object).or(Some(p)))
        .is_some_and(|rules| {
            rules.values().any(|arr| {
                arr.as_array().is_some_and(|items| {
                    items
                        .iter()
                        .any(|item| item.get("approval").is_some_and(|a| !a.is_null()))
                })
            })
        });
    let mut keys = BTreeSet::new();
    let contract_files = doc
        .get("self_test")
        .and_then(|s| s.get("collect"))
        .and_then(|c| c.get("contract_files"))
        .and_then(Value::as_object);
    if has_approvals {
        keys.extend(file_digests.keys().cloned());
    } else {
        keys.extend(
            doc.get("topology")
                .and_then(|t| t.get("modules"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|m| m.get("path")?.as_str().map(str::to_owned)),
        );
        if let Some(cf) = contract_files {
            keys.extend(cf.keys().cloned());
        }
        if !config_path.is_empty() {
            keys.insert(config_path.to_owned());
        }
    }
    for path in keys {
        if let Some(digest) = file_digests
            .get(&path)
            .map(String::as_str)
            .or_else(|| extra_site_digests.get(&path).map(String::as_str))
            .or_else(|| contract_files.and_then(|cf| cf.get(&path)?.as_str()))
            .filter(|d| is_sha256_hex(d))
        {
            tables.source.push(SourceRow {
                path,
                digest: Some(digest.to_owned()),
            });
        }
    }

    let mut excluded = BTreeSet::new();
    if let Some(arr) = doc.get("excluded_sources").and_then(Value::as_array) {
        for p in arr.iter().filter_map(Value::as_str) {
            excluded.insert(p.to_owned());
        }
    }
    tables.excluded = excluded.into_iter().collect();
}

fn populate_rust_indirect_calls(
    doc: &Map<String, Value>,
    out: &mut Vec<RustIndirectCallRow>,
) -> Result<(), String> {
    let mut seq = 0i64;
    if let Some(single) = doc.get("rust_indirect_calls").and_then(Value::as_object) {
        push_indirect_windows(single, None, &mut seq, out)?;
    }
    if let Some(parts) = doc
        .get("system")
        .and_then(|s| s.get("parts"))
        .and_then(Value::as_array)
    {
        for p in parts.iter().filter_map(Value::as_object) {
            let part_id = opt_text(p.get("id"));
            if let Some(ind) = p.get("rust_indirect_calls").and_then(Value::as_object) {
                push_indirect_windows(ind, part_id.as_deref(), &mut seq, out)?;
            }
        }
    }
    Ok(())
}

fn push_indirect_windows(
    report: &Map<String, Value>,
    part: Option<&str>,
    seq: &mut i64,
    out: &mut Vec<RustIndirectCallRow>,
) -> Result<(), String> {
    let Some(wins) = report.get("windows").and_then(Value::as_array) else {
        return Ok(());
    };
    for w in wins {
        let site_id = w.as_object().and_then(|o| opt_text(o.get("site")));
        out.push(RustIndirectCallRow {
            seq: *seq,
            part: part.map(str::to_owned),
            site_id,
            body_json: compact_json(w)?,
        });
        *seq += 1;
    }
    Ok(())
}

pub(crate) fn populate_collection_gaps(
    doc: &Map<String, Value>,
    out: &mut Vec<CollectionGapRow>,
) -> Result<(), String> {
    let Some(items) = doc.get("collection_gaps").and_then(Value::as_array) else {
        return Ok(());
    };
    for (idx, item) in items.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let evidence = obj
            .get("evidence")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        out.push(CollectionGapRow {
            seq: i64::try_from(idx).unwrap_or(i64::MAX),
            id: opt_text(obj.get("id")),
            part: opt_text(obj.get("part")),
            kind: text_or(obj.get("kind"), ""),
            reason: text_or(obj.get("reason"), ""),
            evidence_json: compact_json(&evidence)?,
            body_json: Some(compact_json(item)?),
        });
    }
    Ok(())
}

pub(crate) fn populate_coverage_parts(
    doc: &Map<String, Value>,
    out: &mut Vec<CoveragePartRow>,
) -> Result<(), String> {
    let mut cov_by_part: BTreeMap<String, &Map<String, Value>> = BTreeMap::new();
    if let Some(arr) = doc.get("coverage").and_then(Value::as_array) {
        for item in arr.iter().filter_map(Value::as_object) {
            let p = opt_text(item.get("part")).unwrap_or_default();
            cov_by_part.insert(p, item);
        }
    }
    let mut exp_by_part: BTreeMap<String, &Map<String, Value>> = BTreeMap::new();
    if let Some(arr) = doc.get("explorer").and_then(Value::as_array) {
        for item in arr.iter().filter_map(Value::as_object) {
            let p = opt_text(item.get("part")).unwrap_or_default();
            exp_by_part.insert(p, item);
        }
    }
    let mut parts: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    if let Some(arr) = doc.get("explorer").and_then(Value::as_array) {
        for item in arr.iter().filter_map(Value::as_object) {
            let p = opt_text(item.get("part")).unwrap_or_default();
            if seen.insert(p.clone()) {
                parts.push(p);
            }
        }
    }
    for p in cov_by_part.keys() {
        if seen.insert(p.clone()) {
            parts.push(p.clone());
        }
    }

    for part in parts {
        let cov = cov_by_part.get(&part).copied();
        let exp = exp_by_part.get(&part).copied();
        out.push(build_coverage_part_row(&part, cov, exp)?);
    }
    Ok(())
}

fn build_coverage_part_row(
    part: &str,
    cov: Option<&Map<String, Value>>,
    exp: Option<&Map<String, Value>>,
) -> Result<CoveragePartRow, String> {
    let snap = cov
        .and_then(|c| c.get("snapshot"))
        .and_then(Value::as_object);
    let states = cov.and_then(|c| c.get("states")).and_then(Value::as_object);
    let counts = cov.and_then(|c| c.get("counts")).and_then(Value::as_object);
    let (files_indexed, files_with_symbols, files_with_calls, syms, calls, imps) =
        compute_explorer_counts(exp);

    Ok(CoveragePartRow {
        part: part.to_owned(),
        language: exp
            .and_then(|e| opt_text(e.get("language")))
            .or_else(|| cov.and_then(|c| opt_text(c.get("language")))),
        built_at_head: snap.and_then(|s| opt_text(s.get("git_head"))),
        built_dirty: snap.and_then(|s| s.get("dirty")).and_then(Value::as_bool),
        source_digest: cov.and_then(|c| opt_text(c.get("source_digest"))),
        state_source: states.and_then(|s| opt_text(s.get("source"))),
        state_windows: states.and_then(|s| opt_text(s.get("windows"))),
        state_source_calls: states.and_then(|s| opt_text(s.get("source_calls"))),
        files_indexed,
        files_with_symbols,
        files_with_calls,
        symbols_count: syms,
        calls_count: calls,
        imports_count: imps,
        entry_points_json: exp
            .and_then(|e| e.get("entry_points"))
            .filter(|v| !v.is_null())
            .map(compact_json)
            .transpose()?,
        selected_files_json: cov
            .and_then(|c| c.get("selected_files"))
            .map(compact_json)
            .transpose()?,
        source_call_limitations_json: cov
            .and_then(|c| c.get("source_call_limitations"))
            .map(compact_json)
            .transpose()?,
        inputs_count: cov
            .and_then(|c| c.get("inputs"))
            .and_then(Value::as_array)
            .map(|a| i64::try_from(a.len()).unwrap_or(i64::MAX))
            .or_else(|| {
                counts
                    .and_then(|c| c.get("inputs").or_else(|| c.get("files")))
                    .and_then(Value::as_i64)
            }),
        gap_ids_json: cov
            .and_then(|c| c.get("gap_ids"))
            .map(compact_json)
            .transpose()?,
    })
}

type ExplorerCounts = (
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
);

fn compute_explorer_counts(exp: Option<&Map<String, Value>>) -> ExplorerCounts {
    let Some(e) = exp else {
        return (None, None, None, None, None, None);
    };
    let files = e.get("files").and_then(Value::as_array);
    let mod_to_path: Vec<(&str, &str)> = files
        .map(|arr| {
            arr.iter()
                .filter_map(|f| {
                    let o = f.as_object()?;
                    Some((o.get("module")?.as_str()?, o.get("path")?.as_str()?))
                })
                .collect()
        })
        .unwrap_or_default();
    let files_indexed = files.map(|_| {
        let unique: BTreeSet<&str> = mod_to_path.iter().map(|(_, p)| *p).collect();
        unique.len() as i64
    });

    let count_kind = |section: &str, mod_key: &str| -> (Option<i64>, Option<i64>) {
        let Some(rows) = e.get(section).and_then(Value::as_array) else {
            return (None, None);
        };
        let count = rows.len() as i64;
        if mod_key.is_empty() || files.is_none() {
            return (Some(count), None);
        }
        let mods: BTreeSet<&str> = rows
            .iter()
            .filter_map(|r| r.get(mod_key)?.as_str())
            .collect();
        let with_files: BTreeSet<&str> = mod_to_path
            .iter()
            .filter(|(m, _)| mods.contains(m))
            .map(|(_, p)| *p)
            .collect();
        (Some(count), Some(with_files.len() as i64))
    };

    let (syms, files_with_syms) = count_kind("symbols", "module");
    let (calls, files_with_calls) = count_kind("calls", "source_module");
    let (imps, _) = count_kind("imports", "");
    (
        files_indexed,
        files_with_syms,
        files_with_calls,
        syms,
        calls,
        imps,
    )
}

fn populate_topology_target_holds(
    doc: &Map<String, Value>,
    out: &mut Vec<TopologyTargetHoldRow>,
) -> Result<(), String> {
    let Some(items) = doc
        .get("topology")
        .and_then(|t| t.get("target_holds"))
        .and_then(|th| th.get("items"))
        .and_then(Value::as_array)
    else {
        return Ok(());
    };
    for (idx, item) in items.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let evidence = obj
            .get("evidence")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let total = obj
            .get("evidence_total")
            .and_then(Value::as_i64)
            .unwrap_or(evidence.len() as i64);
        let truncated = obj
            .get("evidence_truncated")
            .and_then(Value::as_i64)
            .or_else(|| {
                obj.get("evidence_truncated")
                    .and_then(Value::as_bool)
                    .map(i64::from)
            })
            .unwrap_or(0);
        out.push(TopologyTargetHoldRow {
            seq: i64::try_from(idx).unwrap_or(i64::MAX),
            fact_id: text_or(obj.get("fact_id"), ""),
            source: text_or(obj.get("source"), ""),
            part: opt_text(obj.get("part")),
            evidence_total: total,
            evidence_truncated: truncated,
            evidence_json: compact_json(&evidence)?,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_part_reads_inputs_array_and_gap_ids() {
        let doc: Map<String, Value> = serde_json::from_value(serde_json::json!({
            "coverage": [{
                "part": "core",
                "inputs": [{ "kind": "file" }, { "kind": "file" }],
                "gap_ids": ["G1", "G2"]
            }]
        }))
        .expect("doc");
        let mut out = Vec::new();
        populate_coverage_parts(&doc, &mut out).expect("cov");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].inputs_count, Some(2));
        assert_eq!(out[0].gap_ids_json.as_deref(), Some(r#"["G1","G2"]"#));
    }
}
