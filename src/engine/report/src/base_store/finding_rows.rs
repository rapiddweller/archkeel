// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Projection of canonical findings (`violation`) and undecided items (`gap`) for Base stores.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_store::{GapLocationRow, GapRow, ViolationRow};
use serde_json::{Map, Value};

use super::location_index::{compact_json, opt_text, python_spaced_json_len, text_or};

pub(crate) fn populate_violations(
    doc: &Map<String, Value>,
    verif: &Map<String, Value>,
    topology: Option<&Map<String, Value>>,
    rule_kinds: &BTreeMap<String, String>,
    out: &mut Vec<ViolationRow>,
    extra_site_digests: &mut BTreeMap<String, String>,
    site_paths: &mut Vec<(String, i64)>,
) -> Result<(), String> {
    let Some(findings) = verif.get("findings").and_then(Value::as_array) else {
        return Err("the core frame has no canonical verification.findings".to_owned());
    };
    let (comp_ids, mod_owner, path_owner) = ownership_maps(topology);

    for (number, raw) in findings.iter().enumerate() {
        let Some(entry) = raw.as_object() else {
            continue;
        };
        let canonical = canonical_finding(entry);
        let rule = text_or(canonical.get("rule"), "");
        let subject = finding_subject(&canonical);
        let at = finding_at(&canonical);
        let basis = finding_basis(canonical.get("origin"));
        let components = finding_components(&canonical, &comp_ids, &mod_owner, &path_owner);
        collect_site_paths(&canonical, doc, extra_site_digests, site_paths);

        let mut body = canonical.clone();
        body.insert("rule".to_owned(), Value::String(rule.clone()));
        body.insert("basis".to_owned(), Value::String(basis.to_owned()));
        body.insert("subject".to_owned(), Value::String(subject));
        if let Some(at_str) = &at {
            body.insert("at".to_owned(), Value::String(at_str.clone()));
        }
        body.insert(
            "components".to_owned(),
            Value::Array(components.into_iter().map(Value::String).collect()),
        );

        out.push(ViolationRow {
            id: format!("{number:08}"),
            rule: rule.clone(),
            finding_id: opt_text(canonical.get("id")),
            kind: rule_kinds.get(&rule).cloned(),
            status: text_or(canonical.get("status"), "FAIL"),
            source_component: opt_text(canonical.get("source_component")),
            target_component: opt_text(canonical.get("target_component")),
            source: opt_text(canonical.get("source")),
            target: opt_text(canonical.get("target")),
            cause: opt_text(canonical.get("cause")),
            observed_binding: opt_text(canonical.get("observed_binding")),
            contract_declaration: opt_text(canonical.get("contract_declaration")),
            at,
            body_json: compact_json(&body)?,
        });
    }
    Ok(())
}

fn collect_site_paths(
    canonical: &Map<String, Value>,
    doc: &Map<String, Value>,
    extra_site_digests: &mut BTreeMap<String, String>,
    site_paths: &mut Vec<(String, i64)>,
) {
    let Some(locs) = canonical.get("locations").and_then(Value::as_array) else {
        return;
    };
    for loc in locs.iter().filter_map(Value::as_object) {
        let Some(p) = loc.get("path").and_then(Value::as_str) else {
            continue;
        };
        let Some(l) = loc.get("line").and_then(Value::as_i64).filter(|&l| l >= 1) else {
            continue;
        };
        if let Some(d) = doc
            .get("sources")
            .and_then(|s| s.get(p))
            .and_then(Value::as_str)
        {
            extra_site_digests.insert(p.to_owned(), d.to_owned());
        }
        site_paths.push((p.to_owned(), l));
    }
}

pub(crate) fn populate_gaps(
    doc: &Map<String, Value>,
    verif: &Map<String, Value>,
    locations: Option<&Map<String, Value>>,
    out: &mut Vec<GapRow>,
    out_locs: &mut Vec<GapLocationRow>,
) -> Result<(), String> {
    let mut rows: Vec<(String, String, String, String, Value)> = Vec::new();
    if let Some(gaps) = doc.get("gaps").and_then(Value::as_array) {
        for g in gaps.iter().filter_map(Value::as_object) {
            rows.push(contract_gap_as_gap(g));
        }
    }
    if let Some(cgaps) = doc.get("collection_gaps").and_then(Value::as_array) {
        for g in cgaps.iter().filter_map(Value::as_object) {
            rows.push(collection_gap_as_gap(g, locations));
        }
    }
    if let Some(unknowns) = verif.get("unknown").and_then(Value::as_array) {
        for u in unknowns.iter().filter_map(Value::as_object) {
            rows.push(unknown_rule_as_gap(u));
        }
    }
    rows.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.3.cmp(&b.3))
    });
    for (number, (kind, subject, at, reason, body)) in rows.into_iter().enumerate() {
        let obj = body.as_object();
        let gap_id = format!("{number:08}");
        if let (Some(locs), Some(ev_ids)) = (
            locations,
            obj.and_then(|o| o.get("evidence_ids"))
                .and_then(Value::as_array),
        ) {
            for (seq, ev_id) in ev_ids.iter().filter_map(Value::as_str).enumerate() {
                let Some(loc) = locs.get(ev_id).and_then(Value::as_object) else {
                    continue;
                };
                let (Some(path), Some(line)) = (
                    loc.get("path").and_then(Value::as_str),
                    loc.get("line").and_then(Value::as_i64),
                ) else {
                    continue;
                };
                out_locs.push(GapLocationRow {
                    gap_id: gap_id.clone(),
                    seq: i64::try_from(seq).unwrap_or(i64::MAX),
                    path: path.to_owned(),
                    line,
                    end_line: loc.get("end_line").and_then(Value::as_i64),
                    col: loc.get("column").and_then(Value::as_i64),
                });
            }
        }
        out.push(GapRow {
            id: gap_id,
            kind,
            rule: obj.and_then(|o| opt_text(o.get("rule"))),
            subject,
            reason,
            at: (!at.is_empty()).then_some(at),
            part: obj.and_then(|o| opt_text(o.get("part"))),
            body_json: compact_json(&body)?,
        });
    }
    Ok(())
}

fn contract_gap_as_gap(g: &Map<String, Value>) -> (String, String, String, String, Value) {
    let kind = text_or(g.get("kind"), "");
    let subject = text_or(g.get("subject"), "");
    let reason = text_or(g.get("reason"), "");
    let mut body = Map::new();
    body.insert("kind".to_owned(), Value::String(kind.clone()));
    body.insert("basis".to_owned(), Value::String("unknown".to_owned()));
    body.insert("subject".to_owned(), Value::String(subject.clone()));
    body.insert("reason".to_owned(), Value::String(reason.clone()));
    if let Some(act) = opt_text(g.get("action")) {
        body.insert("action".to_owned(), Value::String(act));
    }
    if let Some(part) = opt_text(g.get("part")) {
        body.insert("part".to_owned(), Value::String(part));
    }
    (kind, subject, String::new(), reason, Value::Object(body))
}

fn collection_gap_as_gap(
    g: &Map<String, Value>,
    locations: Option<&Map<String, Value>>,
) -> (String, String, String, String, Value) {
    let kind = text_or(g.get("kind"), "");
    let subjects: Vec<String> = g
        .get("subjects")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let subject = subjects.join(", ");
    let reason = text_or(g.get("reason"), "");
    let evidence = g
        .get("evidence")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let at = evidence
        .iter()
        .filter_map(Value::as_str)
        .find_map(|key| {
            let loc = locations?.get(key)?.as_object()?;
            let path = loc.get("path")?.as_str()?;
            let line = loc.get("line")?.as_i64()?;
            Some(format!("{path}:{line}"))
        })
        .unwrap_or_default();

    let mut body = Map::new();
    body.insert("kind".to_owned(), Value::String(kind.clone()));
    body.insert("basis".to_owned(), Value::String("unknown".to_owned()));
    body.insert("subject".to_owned(), Value::String(subject.clone()));
    body.insert("reason".to_owned(), Value::String(reason.clone()));
    if !at.is_empty() {
        body.insert("at".to_owned(), Value::String(at.clone()));
    }
    if let Some(part) = opt_text(g.get("part")) {
        body.insert("part".to_owned(), Value::String(part));
    }
    body.insert(
        "subjects".to_owned(),
        Value::Array(subjects.into_iter().map(Value::String).collect()),
    );
    if let Some(detail) = opt_text(g.get("detail")) {
        body.insert("detail".to_owned(), Value::String(detail));
    }
    if let Some(fid) = opt_text(g.get("id")) {
        body.insert("fact_id".to_owned(), Value::String(fid));
        body.insert("evidence_ids".to_owned(), Value::Array(evidence));
    }
    (kind, subject, at, reason, Value::Object(body))
}

fn unknown_rule_as_gap(u: &Map<String, Value>) -> (String, String, String, String, Value) {
    let rule = text_or(u.get("rule"), "");
    let why = opt_text(u.get("why"));
    let missing = opt_text(u.get("missing"));
    let guidance = opt_text(u.get("guidance"));
    let rationale = opt_text(u.get("rationale"));
    let raw_holds = u
        .get("holds")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let (holds, holds_total, holds_truncated) = bound_holds(raw_holds, 4096);
    let first_hold = holds
        .iter()
        .filter_map(|h| h.as_object()?.get("reason")?.as_str())
        .find(|s| !s.is_empty())
        .map(str::to_owned);
    let reason = missing
        .clone()
        .or(first_hold)
        .or_else(|| why.clone())
        .unwrap_or_else(|| "rule undecided".to_owned());

    let mut body = Map::new();
    body.insert("kind".to_owned(), Value::String("rule_unknown".to_owned()));
    body.insert("basis".to_owned(), Value::String("unknown".to_owned()));
    body.insert("subject".to_owned(), Value::String(rule.clone()));
    body.insert("reason".to_owned(), Value::String(reason.clone()));
    if let Some(act) = &guidance {
        body.insert("action".to_owned(), Value::String(act.clone()));
    }
    body.insert("rule".to_owned(), Value::String(rule.clone()));
    body.insert("why".to_owned(), why.map_or(Value::Null, Value::String));
    body.insert(
        "missing".to_owned(),
        missing.map_or(Value::Null, Value::String),
    );
    body.insert("holds".to_owned(), Value::Array(holds));
    body.insert(
        "guidance".to_owned(),
        guidance.map_or(Value::Null, Value::String),
    );
    body.insert(
        "rationale".to_owned(),
        rationale.map_or(Value::Null, Value::String),
    );
    if holds_truncated {
        body.insert(
            "holds_total".to_owned(),
            Value::Number((holds_total as u64).into()),
        );
        body.insert("holds_truncated".to_owned(), Value::Bool(true));
    }
    (
        "rule_unknown".to_owned(),
        rule,
        String::new(),
        reason,
        Value::Object(body),
    )
}

fn bound_holds(holds: Vec<Value>, budget: usize) -> (Vec<Value>, usize, bool) {
    let total = holds.len();
    if total == 0 {
        return (Vec::new(), 0, false);
    }
    if python_spaced_json_len(&holds) <= budget {
        return (holds, total, false);
    }
    let mut kept = Vec::new();
    for item in holds {
        kept.push(item);
        if kept.len() > 1 && python_spaced_json_len(&kept) > budget {
            kept.pop();
            break;
        }
    }
    let truncated = kept.len() < total;
    (kept, total, truncated)
}

fn ownership_maps(
    topology: Option<&Map<String, Value>>,
) -> (
    BTreeSet<String>,
    BTreeMap<String, String>,
    BTreeMap<String, String>,
) {
    let mut comp_ids = BTreeSet::new();
    let mut mod_owner = BTreeMap::new();
    let mut path_owner = BTreeMap::new();
    let Some(topo) = topology else {
        return (comp_ids, mod_owner, path_owner);
    };
    for id in topo
        .get("components")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|c| c.get("id")?.as_str())
    {
        comp_ids.insert(id.to_owned());
    }
    for m in topo
        .get("modules")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
    {
        let Some(comp) = m.get("component").and_then(Value::as_str) else {
            continue;
        };
        if let Some(name) = m.get("name").and_then(Value::as_str) {
            mod_owner.insert(name.to_owned(), comp.to_owned());
        }
        if let Some(path) = m.get("path").and_then(Value::as_str) {
            path_owner.insert(path.to_owned(), comp.to_owned());
        }
    }
    (comp_ids, mod_owner, path_owner)
}

fn canonical_finding(entry: &Map<String, Value>) -> Map<String, Value> {
    let mut norm = Map::new();
    norm.insert("id".to_owned(), Value::Null);
    norm.insert("status".to_owned(), Value::String("FAIL".to_owned()));
    norm.insert("source_component".to_owned(), Value::Null);
    norm.insert("target_component".to_owned(), Value::Null);
    norm.insert("target".to_owned(), Value::Null);
    norm.insert("observed_binding".to_owned(), Value::Null);
    norm.insert("contract_declaration".to_owned(), Value::Null);
    norm.insert("evidence".to_owned(), Value::Array(Vec::new()));
    norm.insert("locations".to_owned(), Value::Array(Vec::new()));
    norm.insert("origin".to_owned(), Value::String("unspecified".to_owned()));
    norm.insert("guidance".to_owned(), Value::Null);
    norm.insert("rationale".to_owned(), Value::Null);
    norm.insert("from_declared_reach".to_owned(), Value::Bool(false));
    norm.insert("declared_by".to_owned(), Value::Array(Vec::new()));
    norm.insert("members".to_owned(), Value::Null);
    norm.insert("path".to_owned(), Value::Array(Vec::new()));
    for (k, v) in entry {
        norm.insert(k.clone(), v.clone());
    }
    norm
}

fn finding_subject(c: &Map<String, Value>) -> String {
    let source = text_or(c.get("source"), "");
    match c.get("target").and_then(Value::as_str) {
        Some(t) => format!("{source} -> {t}"),
        None => source,
    }
}

fn finding_at(c: &Map<String, Value>) -> Option<String> {
    let locs = c.get("locations")?.as_array()?;
    for loc in locs.iter().filter_map(Value::as_object) {
        if let (Some(p), Some(l)) = (
            loc.get("path").and_then(Value::as_str),
            loc.get("line").and_then(Value::as_i64),
        ) {
            return Some(format!("{p}:{l}"));
        }
    }
    None
}

fn finding_basis(origin: Option<&Value>) -> &'static str {
    match origin.and_then(Value::as_str) {
        Some("observed" | "static" | "measured") => "proven",
        Some("declared") => "declared",
        _ => "unknown",
    }
}

fn owner_of(
    val: Option<&Value>,
    comp_ids: &BTreeSet<String>,
    mod_owner: &BTreeMap<String, String>,
    path_owner: &BTreeMap<String, String>,
) -> Option<String> {
    let name = val.and_then(Value::as_str).filter(|s| !s.is_empty())?;
    if comp_ids.contains(name) {
        return Some(name.to_owned());
    }
    mod_owner
        .get(name)
        .or_else(|| path_owner.get(name))
        .cloned()
}

fn finding_components(
    c: &Map<String, Value>,
    comp_ids: &BTreeSet<String>,
    mod_owner: &BTreeMap<String, String>,
    path_owner: &BTreeMap<String, String>,
) -> Vec<String> {
    let mut found = BTreeSet::new();
    for key in ["source_component", "target_component", "component"] {
        if let Some(v) = c.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()) {
            found.insert(v.to_owned());
        }
    }
    collect_path_components(c, comp_ids, mod_owner, path_owner, &mut found);
    for m in c
        .get("members")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(o) = owner_of(Some(m), comp_ids, mod_owner, path_owner) {
            found.insert(o);
        }
    }
    if c.get("source_component").is_none_or(Value::is_null) {
        if let Some(o) = owner_of(c.get("source"), comp_ids, mod_owner, path_owner) {
            found.insert(o);
        }
        if c.get("target_component").is_none_or(Value::is_null) {
            add_location_owners(c.get("locations"), path_owner, &mut found);
        }
    }
    found.into_iter().collect()
}

fn collect_path_components(
    c: &Map<String, Value>,
    comp_ids: &BTreeSet<String>,
    mod_owner: &BTreeMap<String, String>,
    path_owner: &BTreeMap<String, String>,
    found: &mut BTreeSet<String>,
) {
    let steps = c
        .get("path")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    for step in steps.filter_map(Value::as_object) {
        for k in ["source_component", "target_component"] {
            if let Some(v) = step
                .get(k)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                found.insert(v.to_owned());
            }
        }
        for k in ["from", "to", "source", "target"] {
            if let Some(o) = owner_of(step.get(k), comp_ids, mod_owner, path_owner) {
                found.insert(o);
            }
        }
        add_location_owners(step.get("locations"), path_owner, found);
    }
}

fn add_location_owners(
    locations: Option<&Value>,
    path_owner: &BTreeMap<String, String>,
    found: &mut BTreeSet<String>,
) {
    for p in locations
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|l| l.get("path")?.as_str())
    {
        if let Some(o) = path_owner.get(p) {
            found.insert(o.clone());
        }
    }
}
