// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Projection of verification windows, patterns, premises, and engineering observations.

use archkeel_store::{
    AccessConformanceRow, BaseTables, EngineeringObservationRow, RulePremiseRow, RuleWindowRow,
    VerificationWindowRow, WindowInventoryRow, WindowPatternRow,
};
use serde_json::{Map, Value};

use super::location_index::{compact_json, opt_text, text_or};

pub(crate) fn populate_window_and_premise_tables(
    doc: &Map<String, Value>,
    tables: &mut BaseTables,
) -> Result<(), String> {
    populate_verification_windows(doc, &mut tables.verification_window)?;
    populate_rule_windows(doc, &mut tables.rule_window)?;
    populate_window_patterns(doc, &mut tables.window_pattern)?;
    populate_window_inventory(doc, &mut tables.window_inventory)?;
    populate_rule_premises(doc, &mut tables.rule_premise)?;
    let locations = doc.get("locations").and_then(Value::as_object);
    populate_engineering(doc, locations, &mut tables.engineering_observation)?;
    Ok(())
}

fn populate_verification_windows(
    doc: &Map<String, Value>,
    out: &mut Vec<VerificationWindowRow>,
) -> Result<(), String> {
    let locations = doc.get("locations").and_then(Value::as_object);
    let Some(map) = doc.get("windows").and_then(Value::as_object) else {
        return Ok(());
    };
    for (rule, items) in map {
        let Some(arr) = items.as_array() else {
            continue;
        };
        for item in arr {
            let Some(obj) = item.as_object() else {
                continue;
            };
            let id = text_or(obj.get("id"), "");
            let window_kind = text_or(obj.get("window_kind"), "");
            let comp = obj.get("component").and_then(Value::as_object);
            let component_kind = comp.and_then(|c| opt_text(c.get("kind")));
            let component_id = comp.and_then(|c| opt_text(c.get("component_id")));
            let ev_id = obj
                .get("evidence")
                .and_then(Value::as_array)
                .and_then(|v| v.first())
                .and_then(Value::as_str);
            let loc = ev_id.and_then(|eid| locations?.get(eid)?.as_object());
            let file = loc
                .and_then(|l| opt_text(l.get("path")))
                .or_else(|| opt_text(obj.get("file")));
            let line = loc
                .and_then(|l| l.get("line"))
                .and_then(Value::as_i64)
                .or_else(|| obj.get("line").and_then(Value::as_i64));
            let approved = obj.get("approval").is_some_and(|v| !v.is_null());
            out.push(VerificationWindowRow {
                rule: rule.clone(),
                id,
                window_kind,
                component_kind,
                component_id,
                file,
                line,
                approved,
                body_json: compact_json(item)?,
            });
        }
    }
    Ok(())
}

fn populate_rule_windows(
    doc: &Map<String, Value>,
    out: &mut Vec<RuleWindowRow>,
) -> Result<(), String> {
    let Some(map) = doc.get("rule_windows").and_then(Value::as_object) else {
        return Ok(());
    };
    for (rule, item) in map {
        let ids = item
            .get("ids")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        out.push(RuleWindowRow {
            rule: rule.clone(),
            ids_json: compact_json(&ids)?,
            body_json: Some(compact_json(item)?),
        });
    }
    Ok(())
}

fn populate_window_patterns(
    doc: &Map<String, Value>,
    out: &mut Vec<WindowPatternRow>,
) -> Result<(), String> {
    let Some(map) = doc.get("window_patterns").and_then(Value::as_object) else {
        return Ok(());
    };
    for (rule, by_pat) in map {
        let Some(pat_map) = by_pat.as_object() else {
            continue;
        };
        for (seq, (pat_id, body)) in pat_map.iter().enumerate() {
            out.push(WindowPatternRow {
                rule: rule.clone(),
                seq: i64::try_from(seq).unwrap_or(i64::MAX),
                pattern_id: Some(pat_id.clone()),
                body_json: compact_json(body)?,
            });
        }
    }
    Ok(())
}

fn populate_window_inventory(
    doc: &Map<String, Value>,
    out: &mut Vec<WindowInventoryRow>,
) -> Result<(), String> {
    let Some(map) = doc.get("window_inventory").and_then(Value::as_object) else {
        return Ok(());
    };
    for (rule, body) in map {
        out.push(WindowInventoryRow {
            rule: rule.clone(),
            body_json: compact_json(body)?,
        });
    }
    Ok(())
}

fn populate_rule_premises(
    doc: &Map<String, Value>,
    out: &mut Vec<RulePremiseRow>,
) -> Result<(), String> {
    let mut seq = 0i64;
    if let Some(items) = doc
        .get("verification")
        .and_then(|v| v.get("premises"))
        .and_then(Value::as_array)
    {
        for item in items {
            let obj = item.as_object();
            let rule = obj.map_or_else(String::new, |o| text_or(o.get("rule"), ""));
            out.push(RulePremiseRow {
                rule,
                seq,
                premise_id: obj.and_then(|o| opt_text(o.get("premise_id"))),
                kind: obj.and_then(|o| opt_text(o.get("kind"))),
                body_json: compact_json(item)?,
            });
            seq += 1;
        }
        return Ok(());
    }
    if let Some(map) = doc.get("approvals").and_then(Value::as_object) {
        for (rule, items) in map {
            let Some(arr) = items.as_array() else {
                continue;
            };
            for (idx, item) in arr.iter().enumerate() {
                let obj = item.as_object();
                out.push(RulePremiseRow {
                    rule: rule.clone(),
                    seq: i64::try_from(idx).unwrap_or(i64::MAX),
                    premise_id: obj.and_then(|o| opt_text(o.get("premise_id"))),
                    kind: obj.and_then(|o| opt_text(o.get("kind"))),
                    body_json: compact_json(item)?,
                });
            }
        }
    }
    Ok(())
}

fn populate_engineering(
    doc: &Map<String, Value>,
    locations: Option<&Map<String, Value>>,
    out: &mut Vec<EngineeringObservationRow>,
) -> Result<(), String> {
    let Some(map) = doc.get("engineering").and_then(Value::as_object) else {
        return Ok(());
    };
    for (rule, body) in map {
        let obj = body.as_object();
        let mut enriched = body.clone();
        if let (Some(locs), Some(sites)) = (
            locations,
            enriched
                .as_object_mut()
                .and_then(|o| o.get_mut("sites"))
                .and_then(Value::as_array_mut),
        ) {
            for site in sites {
                let Some(sobj) = site.as_object_mut() else {
                    continue;
                };
                let resolved: Vec<Value> = sobj
                    .get("evidence")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter_map(|eid| locs.get(eid).cloned())
                    .collect();
                if !resolved.is_empty() {
                    sobj.insert("locations".to_owned(), Value::Array(resolved));
                }
            }
        }
        out.push(EngineeringObservationRow {
            id: rule.clone(),
            rule: rule.clone(),
            effect: obj.and_then(|o| opt_text(o.get("effect"))),
            complete: obj
                .and_then(|o| o.get("complete"))
                .and_then(Value::as_bool)
                .unwrap_or(false),
            body_json: compact_json(&enriched)?,
        });
    }
    Ok(())
}

pub(crate) fn populate_access_conformance(
    verif: &Map<String, Value>,
    locations: Option<&Map<String, Value>>,
    out: &mut Vec<AccessConformanceRow>,
    site_paths: &mut Vec<(String, i64)>,
) -> Result<(), String> {
    let Some(items) = verif
        .get("access_conformance")
        .and_then(|v| v.get("items"))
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
        let mut resolved_locs: Vec<Value> = Vec::new();
        for ev in evidence.iter().filter_map(Value::as_str) {
            let Some(loc) = locations.and_then(|m| m.get(ev)) else {
                continue;
            };
            resolved_locs.push(loc.clone());
            if let (Some(p), Some(l)) = (
                loc.get("path").and_then(Value::as_str),
                loc.get("line").and_then(Value::as_i64).filter(|&l| l >= 1),
            ) {
                site_paths.push((p.to_owned(), l));
            }
        }
        let mut enriched = obj.clone();
        enriched.insert("locations".to_owned(), Value::Array(resolved_locs));
        out.push(AccessConformanceRow {
            id: i64::try_from(idx).unwrap_or(i64::MAX),
            rule: text_or(obj.get("rule"), ""),
            source_component: text_or(obj.get("source_component"), ""),
            target_component: text_or(obj.get("target_component"), ""),
            verdict: text_or(obj.get("verdict"), ""),
            fact_id: opt_text(obj.get("fact_id")),
            observed_binding: opt_text(obj.get("observed_binding")),
            contract_declaration: opt_text(obj.get("contract_declaration")),
            granted_operation: opt_text(obj.get("granted_operation")),
            reason: opt_text(obj.get("reason")),
            evidence_json: compact_json(&enriched)?,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_read_window_kind_evidence_and_file_line_fallbacks() {
        let doc: Map<String, Value> = serde_json::from_value(serde_json::json!({
            "locations": {
                "EV1": { "path": "src/x.py", "line": 42 }
            },
            "windows": {
                "R1": [
                    { "id": "W1", "window_kind": "python_import_system", "evidence": ["EV1"] },
                    { "id": "W2", "window_kind": "rust_dispatch", "file": "src/y.rs", "line": 7 }
                ]
            }
        }))
        .expect("doc");
        let mut out = Vec::new();
        populate_verification_windows(&doc, &mut out).expect("windows");
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].window_kind, "python_import_system");
        assert_eq!(
            (out[0].file.as_deref(), out[0].line),
            (Some("src/x.py"), Some(42))
        );
        assert_eq!(out[1].window_kind, "rust_dispatch");
        assert_eq!(
            (out[1].file.as_deref(), out[1].line),
            (Some("src/y.rs"), Some(7))
        );
    }
}
