// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Source navigation witness resolution (`code_navigation`, call upgrade links) and
//! `code_file_gap` projection.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::envelope::SourceCallCandidate;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::nested::{NavigationBinding, NavigationTrust};
use archkeel_store::{CodeFileGapRow, CodeNavigationRow};
use serde_json::{json, Map, Value};

use super::types::{CodePartInput, CodeProjectGap};
use crate::base_store::location_index::{compact_json, extract_site_coords};

#[derive(Clone)]
pub(crate) struct UpgradedCallLink {
    pub(crate) target_definition_id: String,
    pub(crate) binding: Value,
    pub(crate) evidence_ids: Vec<String>,
}

pub(crate) struct NavigationAndGaps {
    pub(crate) locations: Map<String, Value>,
    pub(crate) links_by_part: Vec<BTreeMap<String, UpgradedCallLink>>,
    pub(crate) code_navigation: Vec<CodeNavigationRow>,
    pub(crate) code_file_gap: Vec<CodeFileGapRow>,
    pub(crate) gapped_paths: BTreeSet<(Option<String>, String)>,
}

pub(crate) fn build_navigation_and_gaps(
    code_parts: &[CodePartInput<'_>],
    standalone_gaps: &[CodeProjectGap],
) -> Result<NavigationAndGaps, String> {
    let locations = collect_locations(code_parts);
    let mut nav_by_call_id: BTreeMap<String, CodeNavigationRow> = BTreeMap::new();
    let mut links_by_part = Vec::with_capacity(code_parts.len());

    for part in code_parts {
        let links = resolve_part_navigation(part, &locations, &mut nav_by_call_id)?;
        links_by_part.push(links);
    }

    let ambiguous_call_ids: BTreeSet<String> = nav_by_call_id
        .iter()
        .filter(|(_, row)| row.trust == "ambiguous")
        .map(|(call_id, _)| call_id.clone())
        .collect();
    for links in &mut links_by_part {
        links.retain(|call_id, _| !ambiguous_call_ids.contains(call_id));
    }

    let (code_file_gap, gapped_paths) = collect_file_gaps(code_parts, standalone_gaps, &locations)?;

    Ok(NavigationAndGaps {
        locations,
        links_by_part,
        code_navigation: nav_by_call_id.into_values().collect(),
        code_file_gap,
        gapped_paths,
    })
}

pub(crate) fn collect_locations(code_parts: &[CodePartInput<'_>]) -> Map<String, Value> {
    let mut locations = Map::new();
    for part in code_parts {
        let Some(facts) = part.facts else {
            continue;
        };
        for ev in &facts.evidence {
            locations.insert(
                ev.id.as_str().to_owned(),
                json!({
                    "path": ev.file,
                    "line": ev.line.max(0),
                    "end_line": ev.end_line,
                    "column": ev.column,
                }),
            );
        }
    }
    locations
}

fn resolve_part_navigation(
    part: &CodePartInput<'_>,
    locations: &Map<String, Value>,
    nav_by_call_id: &mut BTreeMap<String, CodeNavigationRow>,
) -> Result<BTreeMap<String, UpgradedCallLink>, String> {
    let candidates_list = &part.explorer.source_call_candidates;
    if candidates_list.is_empty() {
        return Ok(BTreeMap::new());
    }
    let mut candidates: BTreeMap<String, &SourceCallCandidate> = BTreeMap::new();
    let mut ambiguous: BTreeSet<String> = BTreeSet::new();
    for row in candidates_list {
        let key = row.call_id.as_str().to_owned();
        if candidates.contains_key(&key) || row.trust != NavigationTrust::Linked {
            ambiguous.insert(key.clone());
        }
        candidates.insert(key, row);
    }

    let mut imports: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    if let Some(import_rows) = &part.explorer.imports {
        for imp in import_rows {
            imports.insert(
                imp.id.as_str(),
                imp.evidence_ids.iter().map(|id| id.as_str()).collect(),
            );
        }
    }

    let scope = part
        .part_id
        .map(str::to_owned)
        .or_else(|| part.explorer.part.clone());
    let mut links = BTreeMap::new();

    for (key, row) in &candidates {
        let link = (!ambiguous.contains(key))
            .then(|| build_verified_link(row, &candidates, &ambiguous, &imports, locations))
            .flatten()
            .transpose()?;

        let (binding_kind, constructor_id, class_id, import_id, export_id) =
            binding_columns(&row.binding);
        let ev_ids_json = match &link {
            Some(resolved) => compact_json(&resolved.evidence_ids)?,
            None => compact_json(&[
                row.call_evidence.as_str(),
                row.declaration_evidence.as_str(),
            ])?,
        };
        let trust = if ambiguous.contains(key) && row.trust == NavigationTrust::Linked {
            "ambiguous"
        } else {
            match row.trust {
                NavigationTrust::Linked => "linked",
                NavigationTrust::Unverified => "unverified",
            }
        };

        let mut nav_row = CodeNavigationRow {
            call_id: key.clone(),
            part: scope.clone(),
            declaration_id: row.declaration_id.as_str().to_owned(),
            binding_kind: binding_kind.to_owned(),
            constructor_id,
            class_id,
            import_id,
            export_id,
            evidence_ids_json: ev_ids_json,
            trust: trust.to_owned(),
        };
        if let Some(existing) = nav_by_call_id.get_mut(key) {
            existing.trust = "ambiguous".to_owned();
        } else {
            if let Some(resolved) = link {
                links.insert(key.clone(), resolved);
            }
            nav_row.trust = trust.to_owned();
            nav_by_call_id.insert(key.clone(), nav_row);
        }
    }
    Ok(links)
}

fn build_verified_link(
    row: &SourceCallCandidate,
    candidates: &BTreeMap<String, &SourceCallCandidate>,
    ambiguous: &BTreeSet<String>,
    imports: &BTreeMap<&str, Vec<&str>>,
    locations: &Map<String, Value>,
) -> Option<Result<UpgradedCallLink, String>> {
    let mut chain = vec![row.clone()];
    if let NavigationBinding::Constructed {
        constructor_id,
        class_id,
    } = &row.binding
    {
        let ctor_key = constructor_id.as_str();
        if ambiguous.contains(ctor_key) {
            return None;
        }
        let origin = *candidates.get(ctor_key)?;
        if origin.declaration_id.as_str() != class_id.as_str() {
            return None;
        }
        chain.push(origin.clone());
    }

    let mut ids: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut push_unique = |id: &str| {
        if seen.insert(id.to_owned()) {
            ids.push(id.to_owned());
        }
    };

    for candidate in chain {
        push_unique(candidate.call_evidence.as_str());
        push_unique(candidate.declaration_evidence.as_str());
        for field_id in binding_import_fields(&candidate.binding) {
            let receipts = imports.get(field_id).filter(|r| !r.is_empty())?;
            for r in receipts {
                push_unique(r);
            }
        }
    }

    let all_located = ids
        .iter()
        .all(|id| extract_site_coords(locations.get(id)).is_some());
    if !all_located {
        return None;
    }

    Some(
        serde_json::to_value(&row.binding)
            .map_err(|e| e.to_string())
            .map(|binding| UpgradedCallLink {
                target_definition_id: row.declaration_id.as_str().to_owned(),
                binding,
                evidence_ids: ids,
            }),
    )
}

fn binding_import_fields(binding: &NavigationBinding) -> Vec<&str> {
    match binding {
        NavigationBinding::Import { import_id } => vec![import_id.as_str()],
        NavigationBinding::StarExport {
            import_id,
            export_id,
        } => vec![import_id.as_str(), export_id.as_str()],
        _ => Vec::new(),
    }
}

type BindingCols = (
    &'static str,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

fn binding_columns(binding: &NavigationBinding) -> BindingCols {
    match binding {
        NavigationBinding::Module => ("module", None, None, None, None),
        NavigationBinding::Import { import_id } => (
            "import",
            None,
            None,
            Some(import_id.as_str().to_owned()),
            None,
        ),
        NavigationBinding::StarExport {
            import_id,
            export_id,
        } => (
            "star_export",
            None,
            None,
            Some(import_id.as_str().to_owned()),
            Some(export_id.as_str().to_owned()),
        ),
        NavigationBinding::Constructed {
            constructor_id,
            class_id,
        } => (
            "constructed",
            Some(constructor_id.as_str().to_owned()),
            Some(class_id.as_str().to_owned()),
            None,
            None,
        ),
        NavigationBinding::Receiver { class_id } => (
            "receiver",
            None,
            Some(class_id.as_str().to_owned()),
            None,
            None,
        ),
        NavigationBinding::Analyzer { .. } => ("analyzer", None, None, None, None),
    }
}

type GapCollection = (Vec<CodeFileGapRow>, BTreeSet<(Option<String>, String)>);

fn collect_file_gaps(
    code_parts: &[CodePartInput<'_>],
    standalone_gaps: &[CodeProjectGap],
    locations: &Map<String, Value>,
) -> Result<GapCollection, String> {
    let mut rows = Vec::new();
    let mut gapped = BTreeSet::new();

    for part in code_parts {
        let scope = part
            .part_id
            .map(str::to_owned)
            .or_else(|| part.explorer.part.clone());
        if let Some(facts) = part.facts {
            for gap in &facts.coverage.gaps {
                push_fact_gap_rows(gap, &scope, locations, &mut rows, &mut gapped)?;
            }
        }
        if let Some(pg) = part.project_gap {
            push_project_gap(pg, &mut rows)?;
        }
    }

    for pg in standalone_gaps {
        push_project_gap(pg, &mut rows)?;
    }

    Ok((rows, gapped))
}

fn push_fact_gap_rows(
    gap: &archkeel_facts::Record<archkeel_facts::GapFact>,
    scope: &Option<String>,
    locations: &Map<String, Value>,
    rows: &mut Vec<CodeFileGapRow>,
    gapped: &mut BTreeSet<(Option<String>, String)>,
) -> Result<(), String> {
    let kind = gap.kind().as_str().to_owned();
    let reason = gap.title.clone();
    let mut gap_obj = Map::new();
    if let Some(p) = scope {
        gap_obj.insert("part".to_owned(), Value::String(p.clone()));
    }
    gap_obj.insert(
        "id".to_owned(),
        Value::String(gap.fact_id().as_str().to_owned()),
    );
    gap_obj.insert("kind".to_owned(), Value::String(kind.clone()));
    gap_obj.insert(
        "subjects".to_owned(),
        Value::Array(gap.subjects.iter().cloned().map(Value::String).collect()),
    );
    gap_obj.insert("reason".to_owned(), Value::String(reason.clone()));
    gap_obj.insert(
        "evidence".to_owned(),
        Value::Array(
            gap.evidence_ids
                .iter()
                .map(|id| Value::String(id.as_str().to_owned()))
                .collect(),
        ),
    );
    if let Some(detail) = gap.payload().collector_message() {
        gap_obj.insert("detail".to_owned(), Value::String(detail));
    }

    if gap.evidence_ids.is_empty() {
        let mut detail = gap_obj;
        detail.insert("evidence".to_owned(), Value::Null);
        rows.push(CodeFileGapRow {
            seq: i64::try_from(rows.len()).unwrap_or(i64::MAX),
            path: None,
            part: scope.clone(),
            kind,
            reason,
            line: None,
            end_line: None,
            col: None,
            evidence_id: None,
            body: Some(compact_json(&detail)?),
        });
        return Ok(());
    }

    for ev in &gap.evidence_ids {
        let ev_str = ev.as_str();
        let site_val = locations.get(ev_str);
        let coords = extract_site_coords(site_val);
        let path = coords.as_ref().map(|(p, _, _, _)| p.clone()).or_else(|| {
            site_val
                .and_then(|v| v.get("path"))
                .and_then(Value::as_str)
                .map(str::to_owned)
        });
        if let Some(p) = &path {
            gapped.insert((scope.clone(), p.clone()));
        }
        let mut detail = gap_obj.clone();
        if let Some(site_obj) = site_val.and_then(Value::as_object) {
            for (k, v) in site_obj {
                detail.insert(k.clone(), v.clone());
            }
        }
        detail.insert("evidence".to_owned(), Value::String(ev_str.to_owned()));
        rows.push(CodeFileGapRow {
            seq: i64::try_from(rows.len()).unwrap_or(i64::MAX),
            path,
            part: scope.clone(),
            kind: kind.clone(),
            reason: reason.clone(),
            line: coords.as_ref().map(|c| c.1),
            end_line: coords.as_ref().and_then(|c| c.2),
            col: coords.as_ref().and_then(|c| c.3),
            evidence_id: Some(ev_str.to_owned()),
            body: Some(compact_json(&detail)?),
        });
    }
    Ok(())
}

fn push_project_gap(pg: &CodeProjectGap, rows: &mut Vec<CodeFileGapRow>) -> Result<(), String> {
    let reason = format!("{}: {}", pg.manifest, pg.reason);
    let id = if pg.id.is_empty() {
        let key = stable_id(
            "COVERAGE",
            &[
                Part::Text(pg.part.as_deref().unwrap_or("")),
                Part::Text(&pg.manifest),
                Part::Text(&pg.reason),
            ],
        );
        key
    } else {
        pg.id.clone()
    };
    let mut detail = Map::new();
    if let Some(p) = &pg.part {
        detail.insert("part".to_owned(), Value::String(p.clone()));
    }
    detail.insert("id".to_owned(), Value::String(id));
    detail.insert("kind".to_owned(), Value::String("project_gap".to_owned()));
    detail.insert("reason".to_owned(), Value::String(reason.clone()));
    detail.insert(
        "subjects".to_owned(),
        Value::Array(vec![Value::String(pg.manifest.clone())]),
    );
    detail.insert("evidence".to_owned(), Value::Null);
    rows.push(CodeFileGapRow {
        seq: i64::try_from(rows.len()).unwrap_or(i64::MAX),
        path: None,
        part: pg.part.clone(),
        kind: "project_gap".to_owned(),
        reason,
        line: None,
        end_line: None,
        col: None,
        evidence_id: None,
        body: Some(compact_json(&detail)?),
    });
    Ok(())
}
