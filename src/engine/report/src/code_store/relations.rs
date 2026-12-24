// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Code-layer relation delta projection (`call`, `source_call`, `import_site`, `code_superseded_relation`).

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::envelope::CollectionState;
use archkeel_store::{RelationEvidenceRow, RelationKind, RelationResolution, RelationRow};
use serde_json::{Map, Value};

use super::call_upgrade::{fact_locations, project_code_call, NavigationContext};
use super::navigation::UpgradedCallLink;
use super::types::{CodePartInput, CodeStoreContext, PartInventoryCounts};
use crate::base_store::location_index::{array_objs, opt_text, LocationIndex};
use crate::base_store::metrics::BuiltGraphContext;
use crate::base_store::relation_body::{build_relation_with_evidence, SectionKind};
use crate::base_store::relation_records::build_source_call_rows;
use crate::base_store::relation_rows::{
    compute_relation_key, is_known_resolution, published_kind, relation_key, resolve_endpoints,
    DomainKind, ImportCoverage,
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
    topology: &Map<String, Value>,
    locations: &Map<String, Value>,
    links_by_part: &[BTreeMap<String, UpgradedCallLink>],
    context: &CodeStoreContext<'_>,
    index: &mut LocationIndex,
    ctx: &mut BuiltGraphContext,
    counts: &mut PartInventoryCounts,
) -> Result<ProjectedCodeRelations, String> {
    let ids: BTreeSet<String> = code_parts
        .iter()
        .filter_map(|part| part.scope().map(str::to_owned))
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

    project_calls_delta(code_parts, links_by_part, &mut state)?;
    project_source_calls_delta(topology, &mut state)?;
    let imports = project_imports_delta(code_parts, topology, &mut state)?;
    imports.apply(topology, state.ctx)?;

    Ok((
        state.relations,
        state.evidence_rows,
        state.superseded.into_iter().collect(),
    ))
}

fn project_calls_delta(
    parts: &[CodePartInput<'_>],
    links_by_part: &[BTreeMap<String, UpgradedCallLink>],
    state: &mut CodeRelationState<'_>,
) -> Result<(), String> {
    for (part, links) in parts.iter().zip(links_by_part) {
        let scope = part.scope().map(str::to_owned);
        for call in part.explorer.calls.iter().flatten() {
            let key = relation_key(
                SectionKind::Call,
                call.id.as_str().to_owned(),
                scope.as_deref(),
            )?;
            if !state.seen_rel_ids.insert(key.clone()) {
                return Err(format!("duplicate written call {key}"));
            }
            let base = state.context.base_index;
            let base_target = base.resolved_target(&key);
            let navigation = NavigationContext {
                scope: scope.as_deref(),
                base_target,
                links,
                graph: state.ctx,
                locations: state.locations,
                signature_call_candidates: part.explorer.signature_call_candidates,
            };
            let projected = project_code_call(call, &navigation).map_err(|e| e.to_string())?;
            let row = projected.relation_body(&navigation);
            let indexed =
                indexed_resolution(projected.project_target().is_some(), projected.resolution);
            let in_base = base.relation_ids.contains(&key);
            let reuse = match (
                projected.source.as_deref(),
                projected.project_target(),
                indexed,
            ) {
                (Some(source), Some(target), Some(status)) => base.matches_call(
                    &key,
                    source,
                    target,
                    status,
                    call.evidence_ids.iter().map(|id| id.as_str()),
                ),
                _ => false,
            };
            if reuse {
                record_call_counts(
                    &row,
                    scope.as_ref(),
                    Some(RelationResolution::Resolved),
                    state.counts,
                );
                continue;
            }
            record_call_counts(&row, scope.as_ref(), indexed, state.counts);
            if in_base {
                state.superseded.insert(key.clone());
            }
            let source = projected
                .relation_source(&navigation)
                .map_err(|e| e.to_string())?;
            let target = projected.project_target().map(str::to_owned);
            let (rel, ev) = build_relation_with_evidence(
                SectionKind::Call,
                RelationKind::Call,
                RelationKind::Call,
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

fn indexed_resolution(
    has_target: bool,
    resolution: RelationResolution,
) -> Option<RelationResolution> {
    match resolution {
        RelationResolution::Resolved | RelationResolution::SourceCandidate if has_target => {
            Some(resolution)
        }
        _ => None,
    }
}

fn record_call_counts(
    row: &Map<String, Value>,
    scope: Option<&String>,
    indexed: Option<RelationResolution>,
    counts: &mut PartInventoryCounts,
) {
    if let Some(resolution) = indexed {
        counts.statically_resolved_calls += 1;
        counts.source_candidates += i64::from(resolution == RelationResolution::SourceCandidate);
    } else {
        counts.unlinked_calls += 1;
    }
    let Some(ev_path) = first_row_evidence_path(row) else {
        return;
    };
    let entry = counts
        .relations
        .entry((scope.cloned(), ev_path))
        .or_insert((0, 0, 0));
    entry.1 += 1;
    entry.2 += i64::from(indexed.is_none());
}

fn project_source_calls_delta(
    topology: &Map<String, Value>,
    state: &mut CodeRelationState<'_>,
) -> Result<(), String> {
    for row in build_source_call_rows(topology, state.locations)? {
        let raw_source = opt_text(row.get("source"));
        let raw_target = opt_text(row.get("target"));
        let part = opt_text(row.get("part"));
        let (source, target) = resolve_endpoints(
            Some(DomainKind::Module),
            RelationKind::SourceCall,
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
        if state.context.base_index.relation_ids.contains(&key)
            || !state.seen_rel_ids.insert(key.clone())
        {
            continue;
        }
        let (rel, ev) = build_relation_with_evidence(
            SectionKind::SourceCall,
            RelationKind::SourceCall,
            RelationKind::SourceCall,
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

fn project_imports_delta(
    code_parts: &[CodePartInput<'_>],
    topology: &Map<String, Value>,
    state: &mut CodeRelationState<'_>,
) -> Result<ImportCoverage, String> {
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
    let mut imports = ImportCoverage::new(complete_parts);

    for part_obj in array_objs(topology.get("explorer")) {
        let scope = opt_text(part_obj.get("part"));
        for imp in array_objs(part_obj.get("imports")) {
            let row = build_import_row(imp, scope.as_ref(), state.locations);
            let relation_kind = published_kind(RelationKind::ImportSite, &row);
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

            imports.record(
                relation_kind,
                source.as_deref(),
                target.as_deref(),
                res.as_deref(),
                &scope,
            );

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
            if state.context.base_index.relation_ids.contains(&key)
                || !state.seen_rel_ids.insert(key.clone())
            {
                continue;
            }
            let (rel, ev) = build_relation_with_evidence(
                SectionKind::ImportSite,
                RelationKind::ImportSite,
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
    Ok(imports)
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

#[cfg(test)]
mod tests {
    use super::{
        indexed_resolution, record_call_counts, Map, PartInventoryCounts, RelationResolution,
    };

    #[test]
    fn navigation_counts_require_one_target_but_no_file_position() {
        let mut counts = PartInventoryCounts::default();
        for (target, status) in [
            (true, RelationResolution::Resolved),
            (true, RelationResolution::SourceCandidate),
            (false, RelationResolution::Resolved),
            (false, RelationResolution::SourceCandidate),
            (true, RelationResolution::PartiallyResolved),
        ] {
            let indexed = indexed_resolution(target, status);
            record_call_counts(&Map::new(), None, indexed, &mut counts);
        }
        assert_eq!(counts.statically_resolved_calls, 2);
        assert_eq!(counts.source_candidates, 1);
        assert_eq!(counts.unlinked_calls, 3);
        assert!(counts.relations.is_empty());
    }
}
