// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Code-layer relation delta projection (`call`, `source_call`, `import_site`, `code_superseded_relation`).

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::envelope::CollectionState;
use archkeel_store::{RelationEvidenceRow, RelationRow};
use serde_json::{Map, Value};

use super::call_upgrade::{fact_locations, project_code_call};
use super::navigation::UpgradedCallLink;
use super::types::{CodePartInput, CodeStoreContext, PartInventoryCounts};
use crate::base_store::location_index::{array_objs, opt_text, LocationIndex};
use crate::base_store::metrics::BuiltGraphContext;
use crate::base_store::relation_body::{build_relation_with_evidence, SectionKind};
use crate::base_store::relation_records::{build_source_call_rows, update_import_targets};
use crate::base_store::relation_rows::{
    compute_relation_key, is_known_resolution, resolve_endpoints, DomainKind,
};

pub(super) type ProjectedCodeRelations = (Vec<RelationRow>, Vec<RelationEvidenceRow>, Vec<String>);

struct CodeRelationState<'a> {
    part_ids: Option<BTreeSet<String>>,
    context: &'a CodeStoreContext<'a>,
    locations: &'a Map<String, Value>,
    index: &'a mut LocationIndex,
    ctx: &'a mut BuiltGraphContext,
    counts: &'a mut PartInventoryCounts,
    relations: Vec<RelationRow>,
    evidence_rows: Vec<RelationEvidenceRow>,
    superseded: BTreeSet<String>,
    seen_rel_ids: BTreeSet<String>,
    declarations: BTreeMap<String, usize>,
}

#[expect(
    clippy::too_many_arguments,
    reason = "code relation delta projection shares count accumulators and location index"
)]
pub(crate) fn project_code_relations(
    code_parts: &[CodePartInput<'_>],
    exp_maps: &[Map<String, Value>],
    topo_stub: &Map<String, Value>,
    locations: &Map<String, Value>,
    links_by_part: &[BTreeMap<String, UpgradedCallLink>],
    context: &CodeStoreContext<'_>,
    index: &mut LocationIndex,
    ctx: &mut BuiltGraphContext,
    counts: &mut PartInventoryCounts,
) -> Result<ProjectedCodeRelations, String> {
    let ids: BTreeSet<String> = exp_maps
        .iter()
        .filter_map(|p| opt_text(p.get("part")))
        .collect();
    let mut state = CodeRelationState {
        part_ids: (!ids.is_empty()).then_some(ids),
        context,
        locations,
        index,
        ctx,
        counts,
        relations: Vec::new(),
        evidence_rows: Vec::new(),
        superseded: BTreeSet::new(),
        seen_rel_ids: BTreeSet::new(),
        declarations: BTreeMap::new(),
    };

    project_calls_delta(exp_maps, links_by_part, &mut state)?;
    project_source_calls_delta(topo_stub, &mut state)?;
    let (import_targets, partial_modules, complete_parts) =
        project_imports_delta(code_parts, exp_maps, &mut state)?;
    update_import_targets(
        topo_stub,
        state.ctx,
        &import_targets,
        &partial_modules,
        &complete_parts,
    )?;

    Ok((
        state.relations,
        state.evidence_rows,
        state.superseded.into_iter().collect(),
    ))
}

fn project_calls_delta(
    exp_maps: &[Map<String, Value>],
    links_by_part: &[BTreeMap<String, UpgradedCallLink>],
    state: &mut CodeRelationState<'_>,
) -> Result<(), String> {
    for (part_idx, part_obj) in exp_maps.iter().enumerate() {
        let scope = opt_text(part_obj.get("part"));
        let is_ts = part_obj.get("language").and_then(Value::as_str) == Some("typescript");
        let links = &links_by_part[part_idx];
        for call in array_objs(part_obj.get("calls")) {
            let (row, upgraded) = project_code_call(
                call,
                scope.as_deref(),
                is_ts,
                links,
                state.locations,
                state.ctx,
            )?;
            let source = opt_text(row.get("source"));
            let target = opt_text(row.get("target"));
            let res = opt_text(row.get("resolution"));
            let key = compute_relation_key(
                SectionKind::Call,
                &row,
                source.as_deref(),
                target.as_deref(),
                scope.as_deref(),
                &mut state.declarations,
            )?;

            record_call_counts(&row, scope.as_ref(), &target, &res, state.counts);

            let in_base = state.context.base_delta.relation_ids.contains(&key);
            let emit = !in_base
                || (upgraded
                    && !state
                        .context
                        .base_delta
                        .resolved_relation_ids
                        .contains(&key));
            if !emit || !state.seen_rel_ids.insert(key.clone()) {
                continue;
            }
            if in_base {
                state.superseded.insert(key.clone());
            }
            let (rel, ev) = build_relation_with_evidence(
                SectionKind::Call,
                "call",
                "call",
                false,
                key,
                &row,
                source.clone(),
                target.clone(),
                source,
                target,
                scope.clone(),
                state.ctx,
                state.locations,
                state.part_ids.as_ref(),
                state.index,
            )?;
            state.relations.push(rel);
            state.evidence_rows.extend(ev);
        }
    }
    Ok(())
}

fn record_call_counts(
    row: &Map<String, Value>,
    scope: Option<&String>,
    target: &Option<String>,
    res: &Option<String>,
    counts: &mut PartInventoryCounts,
) {
    let linked =
        target.is_some() && matches!(res.as_deref(), Some("resolved" | "source_candidate"));
    if !linked {
        counts.unlinked_calls += 1;
    }
    if target.is_some() && res.as_deref() == Some("source_candidate") {
        counts.source_candidates += 1;
    }
    let Some(ev_path) = first_row_evidence_path(row) else {
        return;
    };
    let entry = counts
        .relations
        .entry((scope.cloned(), ev_path))
        .or_insert((0, 0, 0));
    entry.1 += 1;
    entry.2 += i64::from(!linked);
}

fn project_source_calls_delta(
    topo_stub: &Map<String, Value>,
    state: &mut CodeRelationState<'_>,
) -> Result<(), String> {
    for row in build_source_call_rows(topo_stub, state.locations)? {
        let raw_source = opt_text(row.get("source"));
        let raw_target = opt_text(row.get("target"));
        let part = opt_text(row.get("part"));
        let (source, target) = resolve_endpoints(
            Some(DomainKind::Module),
            "source_call",
            None,
            raw_source.as_deref(),
            raw_target.as_deref(),
            part.as_deref(),
            row.get("source_file"),
            row.get("target_file"),
            &state.ctx.module_fact_ids,
        )?;
        let key = compute_relation_key(
            SectionKind::SourceCall,
            &row,
            source.as_deref(),
            target.as_deref(),
            part.as_deref(),
            &mut state.declarations,
        )?;
        if state.context.base_delta.relation_ids.contains(&key)
            || !state.seen_rel_ids.insert(key.clone())
        {
            continue;
        }
        let (rel, ev) = build_relation_with_evidence(
            SectionKind::SourceCall,
            "source_call",
            "source_call",
            true,
            key,
            &row,
            raw_source,
            raw_target,
            source,
            target,
            part,
            state.ctx,
            state.locations,
            state.part_ids.as_ref(),
            state.index,
        )?;
        state.relations.push(rel);
        state.evidence_rows.extend(ev);
    }
    Ok(())
}

type ImportTargetsState = (
    BTreeMap<String, BTreeSet<String>>,
    BTreeSet<String>,
    BTreeSet<Option<String>>,
);

fn project_imports_delta(
    code_parts: &[CodePartInput<'_>],
    exp_maps: &[Map<String, Value>],
    state: &mut CodeRelationState<'_>,
) -> Result<ImportTargetsState, String> {
    let mut complete_parts = BTreeSet::new();
    for part in code_parts {
        if part
            .facts
            .and_then(|f| f.coverage.scope_states)
            .is_some_and(|s| s.source == CollectionState::Complete)
        {
            complete_parts.insert(part.part_id.map(str::to_owned));
        }
    }
    let mut import_targets: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut partial_modules = BTreeSet::new();

    for part_obj in exp_maps {
        let scope = opt_text(part_obj.get("part"));
        for imp in array_objs(part_obj.get("imports")) {
            let row = build_import_row(imp, scope.as_ref(), state.locations);
            let relation_kind =
                if row.get("inferred_receiver").and_then(Value::as_bool) == Some(true) {
                    "inferred_receiver"
                } else {
                    "import_site"
                };
            let raw_source = opt_text(row.get("source"));
            let raw_target = opt_text(row.get("target"));
            let res = opt_text(row.get("resolution")).filter(|r| is_known_resolution(r));
            let (source, target) = resolve_endpoints(
                Some(DomainKind::Module),
                relation_kind,
                res.as_deref(),
                raw_source.as_deref(),
                raw_target.as_deref(),
                scope.as_deref(),
                row.get("source_file"),
                row.get("target_file"),
                &state.ctx.module_fact_ids,
            )?;

            match (
                relation_kind,
                source.as_deref(),
                target.as_deref(),
                res.as_deref(),
            ) {
                ("import_site", None, _, _) => {
                    complete_parts.remove(&scope);
                }
                ("import_site", Some(s), Some(t), Some("local" | "builtin" | "external")) => {
                    import_targets
                        .entry(s.to_owned())
                        .or_default()
                        .insert(t.to_owned());
                }
                ("import_site", Some(s), _, _) => {
                    partial_modules.insert(s.to_owned());
                }
                _ => {}
            }

            if let Some(ev_path) = first_row_evidence_path(&row) {
                state
                    .counts
                    .relations
                    .entry((scope.clone(), ev_path))
                    .or_insert((0, 0, 0))
                    .0 += 1;
            }

            let key = compute_relation_key(
                SectionKind::ImportSite,
                &row,
                source.as_deref(),
                target.as_deref(),
                scope.as_deref(),
                &mut state.declarations,
            )?;
            if state.context.base_delta.relation_ids.contains(&key)
                || !state.seen_rel_ids.insert(key.clone())
            {
                continue;
            }
            let (rel, ev) = build_relation_with_evidence(
                SectionKind::ImportSite,
                "import_site",
                relation_kind,
                true,
                key,
                &row,
                raw_source,
                raw_target,
                source,
                target,
                scope.clone(),
                state.ctx,
                state.locations,
                state.part_ids.as_ref(),
                state.index,
            )?;
            state.relations.push(rel);
            state.evidence_rows.extend(ev);
        }
    }
    Ok((import_targets, partial_modules, complete_parts))
}

fn build_import_row(
    imp: &Map<String, Value>,
    scope: Option<&String>,
    locations: &Map<String, Value>,
) -> Map<String, Value> {
    let mut row = Map::new();
    for (k, v) in imp {
        row.insert(k.clone(), v.clone());
    }
    row.insert(
        "fact_id".to_owned(),
        imp.get("id").cloned().unwrap_or(Value::Null),
    );
    if let Some(p) = scope {
        row.insert("part".to_owned(), Value::String(p.clone()));
    }
    row.insert(
        "source".to_owned(),
        imp.get("source_module").cloned().unwrap_or(Value::Null),
    );
    row.insert(
        "target".to_owned(),
        imp.get("target_module").cloned().unwrap_or(Value::Null),
    );
    row.insert(
        "evidence".to_owned(),
        Value::Array(fact_locations(imp, locations)),
    );
    row
}

fn first_row_evidence_path(row: &Map<String, Value>) -> Option<String> {
    row.get("evidence")?
        .as_array()?
        .first()?
        .as_object()?
        .get("path")?
        .as_str()
        .map(str::to_owned)
}
