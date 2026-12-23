// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Code-layer relation delta projection (`call`, `source_call`, `import_site`, `code_superseded_relation`).

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::envelope::CollectionState;
use archkeel_store::{RelationEvidenceRow, RelationResolution, RelationRow};
use serde_json::{Map, Value};

use super::call_upgrade::{project_code_call, NavigationContext};
use super::navigation::UpgradedCallLink;
use super::types::{CodePartInput, CodeStoreContext, PartInventoryCounts};
use crate::base_store::call_rows::call_parts;
use crate::base_store::import_rows::{import_ends, import_key, import_parts};
use crate::base_store::location_index::LocationIndex;
use crate::base_store::metrics::BuiltGraphContext;
use crate::base_store::relation_body::{assemble_relation, SectionKind};
use crate::base_store::relation_rows::{relation_key, ImportCoverage};
use crate::base_store::source_call_rows::source_call_parts;
use crate::location::Location;

pub(super) type ProjectedCodeRelations = (Vec<RelationRow>, Vec<RelationEvidenceRow>, Vec<String>);

struct CodeRelationState<'a> {
    context: &'a CodeStoreContext<'a>,
    recorded: &'a BTreeMap<String, Location>,
    index: &'a mut LocationIndex,
    ctx: &'a mut BuiltGraphContext,
    counts: &'a mut PartInventoryCounts,
    relations: Vec<RelationRow>,
    evidence_rows: Vec<RelationEvidenceRow>,
    superseded: BTreeSet<String>,
    seen_rel_ids: BTreeSet<String>,
}

#[expect(
    clippy::too_many_arguments,
    reason = "code relation delta projection shares count accumulators and location index"
)]
pub(crate) fn project_code_relations(
    code_parts: &[CodePartInput<'_>],
    topology: &Map<String, Value>,
    recorded: &BTreeMap<String, Location>,
    links_by_part: &[BTreeMap<String, UpgradedCallLink>],
    context: &CodeStoreContext<'_>,
    index: &mut LocationIndex,
    ctx: &mut BuiltGraphContext,
    counts: &mut PartInventoryCounts,
) -> Result<ProjectedCodeRelations, String> {
    let mut state = CodeRelationState {
        context,
        recorded,
        index,
        ctx,
        counts,
        relations: Vec::new(),
        evidence_rows: Vec::new(),
        superseded: BTreeSet::new(),
        seen_rel_ids: BTreeSet::new(),
    };

    project_calls_delta(code_parts, links_by_part, &mut state)?;
    project_source_calls_delta(code_parts, &mut state)?;
    let imports = project_imports_delta(code_parts, &mut state)?;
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
                locations: state.recorded,
                typescript: part.explorer.language == "typescript",
            };
            let projected = project_code_call(call, &navigation).map_err(|e| e.to_string())?;
            let evidence_path = projected.first_evidence_path(&navigation);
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
                    evidence_path,
                    scope.as_ref(),
                    Some(RelationResolution::Resolved),
                    state.counts,
                );
                continue;
            }
            record_call_counts(evidence_path, scope.as_ref(), indexed, state.counts);
            if in_base {
                state.superseded.insert(key.clone());
            }
            let view = projected.view(&navigation).map_err(|e| e.to_string())?;
            let relation = call_parts(call, view, scope.as_deref(), state.ctx, state.recorded)?;
            let (rel, ev) = assemble_relation(relation, state.ctx, state.index)?;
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
    evidence_path: Option<&str>,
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
    let Some(ev_path) = evidence_path else {
        return;
    };
    let entry = counts
        .relations
        .entry((scope.cloned(), ev_path.to_owned()))
        .or_insert((0, 0, 0));
    entry.1 += 1;
    entry.2 += i64::from(indexed.is_none());
}

fn project_source_calls_delta(
    parts: &[CodePartInput<'_>],
    state: &mut CodeRelationState<'_>,
) -> Result<(), String> {
    for part in parts {
        let scope = part.scope();
        for record in &part.explorer.source_call_candidates {
            let relation = source_call_parts(record, scope, state.ctx, state.recorded)?;
            if state
                .context
                .base_index
                .relation_ids
                .contains(&relation.key)
                || !state.seen_rel_ids.insert(relation.key.clone())
            {
                continue;
            }
            let (rel, ev) = assemble_relation(relation, state.ctx, state.index)?;
            state.relations.push(rel);
            state.evidence_rows.extend(ev);
        }
    }
    Ok(())
}

fn project_imports_delta(
    code_parts: &[CodePartInput<'_>],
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

    for part in code_parts {
        let scope = part.scope().map(str::to_owned);
        for record in part.explorer.imports.iter().flatten() {
            let ends = import_ends(record, scope.as_deref(), state.ctx)?;
            imports.record(
                ends.kind,
                ends.source.as_deref(),
                ends.target.as_deref(),
                Some(record.resolution),
                &scope,
            );
            if let Some(place) = record
                .evidence_ids
                .iter()
                .find_map(|id| state.recorded.get(id.as_str()))
            {
                state
                    .counts
                    .relations
                    .entry((scope.clone(), place.path.clone()))
                    .or_insert((0, 0, 0))
                    .0 += 1;
            }
            let key = import_key(record, scope.as_deref())?;
            if state.context.base_index.relation_ids.contains(&key)
                || !state.seen_rel_ids.insert(key.clone())
            {
                continue;
            }
            let relation = import_parts(
                record,
                ends,
                key,
                scope.as_deref(),
                state.ctx,
                state.recorded,
            )?;
            let (rel, ev) = assemble_relation(relation, state.ctx, state.index)?;
            state.relations.push(rel);
            state.evidence_rows.extend(ev);
        }
    }
    Ok(imports)
}

#[cfg(test)]
mod tests {
    use super::{indexed_resolution, record_call_counts, PartInventoryCounts, RelationResolution};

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
            record_call_counts(None, None, indexed, &mut counts);
        }
        assert_eq!(counts.statically_resolved_calls, 2);
        assert_eq!(counts.source_candidates, 1);
        assert_eq!(counts.unlinked_calls, 3);
        assert!(counts.relations.is_empty());
    }
}
