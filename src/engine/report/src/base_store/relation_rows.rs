// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Relation and relation-evidence projection for the Base store.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::identity::sha256_hex;
use archkeel_store::{RelationEvidenceRow, RelationKind, RelationRow};
use serde_json::{Map, Value};

use super::call_rows::{call_parts, written_view};
use super::import_rows::{import_ends, import_key, import_parts};
use super::location_index::{
    array_objs, canonical_map_json, compact_json, opt_text, record_key, LocationIndex,
};
use super::metrics::{resolve_observed_module, BuiltGraphContext, SourceFile};
use super::relation_body::{assemble_relation, build_relation_with_evidence, SectionKind};
use super::relation_records::{build_connector_call_rows, update_import_targets};
use super::source_call_rows::source_call_parts;
use crate::explorer::ExplorerPart;
use crate::location::Location;

/// What a relation record says about the files of its endpoints.
#[derive(Clone, Copy, Default)]
pub(crate) struct RecordFiles<'a> {
    pub(crate) source: SourceFile<'a>,
    pub(crate) target: SourceFile<'a>,
}

impl<'a> RecordFiles<'a> {
    pub(crate) fn of_row(row: &'a Map<String, Value>) -> Self {
        Self {
            source: SourceFile::of_value(row.get("source_file")),
            target: SourceFile::of_value(row.get("target_file")),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DomainKind {
    Module,
    Part,
    Component,
}

type SectionGroup = (
    SectionKind,
    RelationKind,
    Option<DomainKind>,
    Vec<Map<String, Value>>,
);

struct RelationAcc {
    declarations: BTreeMap<String, usize>,
    imports: ImportCoverage,
    relations: Vec<RelationRow>,
    evidence_rows: Vec<RelationEvidenceRow>,
}

pub(crate) fn build_relations(
    topology: &Map<String, Value>,
    explorer: &[ExplorerPart],
    recorded: &BTreeMap<String, Location>,
    ctx: &mut BuiltGraphContext,
    index: &mut LocationIndex,
) -> Result<(Vec<RelationRow>, Vec<RelationEvidenceRow>), String> {
    let empty = Map::new();
    let locations = topology
        .get("locations")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let part_ids = collect_part_ids(topology);
    let mut acc = RelationAcc {
        declarations: BTreeMap::new(),
        imports: ImportCoverage::new(complete_source_parts(topology)),
        relations: Vec::new(),
        evidence_rows: Vec::new(),
    };

    for part in explorer {
        let scope = part.part.as_deref();
        for call in part.calls.iter().flatten() {
            let view = written_view(call, scope, ctx)?;
            let relation = call_parts(call, view, scope, ctx, recorded)?;
            let (row, evidence) = assemble_relation(relation, ctx, index)?;
            acc.relations.push(row);
            acc.evidence_rows.extend(evidence);
        }
    }

    for (section, base_kind, domain, rows) in collect_sections(topology, locations)? {
        // Typed source calls and imports follow the calls and connectors in the location order.
        if section == SectionKind::Interface {
            for part in explorer {
                let scope = part.part.as_deref();
                for record in &part.source_call_candidates {
                    let relation = source_call_parts(record, scope, ctx, recorded)?;
                    let (row, evidence) = assemble_relation(relation, ctx, index)?;
                    acc.relations.push(row);
                    acc.evidence_rows.extend(evidence);
                }
            }
            for part in explorer {
                let scope = part.part.as_deref();
                for record in part.imports.iter().flatten() {
                    let ends = import_ends(record, scope, ctx)?;
                    acc.imports.record(
                        ends.kind,
                        ends.source.as_deref(),
                        ends.target.as_deref(),
                        Some(record.resolution),
                        &part.part,
                    );
                    let key = import_key(record, scope)?;
                    let relation = import_parts(record, ends, key, scope, ctx, recorded)?;
                    let (row, evidence) = assemble_relation(relation, ctx, index)?;
                    acc.relations.push(row);
                    acc.evidence_rows.extend(evidence);
                }
            }
        }
        for row in rows {
            process_relation_row(
                section,
                base_kind,
                domain,
                row,
                ctx,
                locations,
                part_ids.as_ref(),
                index,
                &mut acc,
            )?;
        }
    }

    acc.imports.apply(topology, ctx)?;
    Ok((acc.relations, acc.evidence_rows))
}

fn collect_sections(
    topology: &Map<String, Value>,
    locations: &Map<String, Value>,
) -> Result<Vec<SectionGroup>, String> {
    Ok(vec![
        (
            SectionKind::Call,
            RelationKind::Call,
            None,
            build_connector_call_rows(topology, locations)?,
        ),
        (
            SectionKind::Interface,
            RelationKind::Interface,
            Some(DomainKind::Part),
            cloned_rows(topology.get("interfaces")),
        ),
        (
            SectionKind::ModuleImport,
            RelationKind::Import,
            Some(DomainKind::Module),
            cloned_rows(topology.get("edges")),
        ),
        (
            SectionKind::ComponentImport,
            RelationKind::Import,
            Some(DomainKind::Component),
            cloned_rows(topology.get("component_edges")),
        ),
        (
            SectionKind::Requires,
            RelationKind::Requires,
            Some(DomainKind::Component),
            cloned_rows(topology.get("requires")),
        ),
    ])
}

#[expect(
    clippy::too_many_arguments,
    reason = "project one relation with its endpoints and evidence"
)]
fn process_relation_row(
    section: SectionKind,
    base_kind: RelationKind,
    domain: Option<DomainKind>,
    row: Map<String, Value>,
    ctx: &BuiltGraphContext,
    locations: &Map<String, Value>,
    part_ids: Option<&BTreeSet<String>>,
    index: &mut LocationIndex,
    acc: &mut RelationAcc,
) -> Result<(), String> {
    let relation_kind = published_kind(base_kind, &row);
    let raw_source = opt_text(row.get("source"));
    let raw_target = opt_text(row.get("target"));
    let part = opt_text(row.get("part"));
    let resolution = matches!(base_kind, RelationKind::Import | RelationKind::ImportSite)
        .then(|| opt_text(row.get("resolution")).filter(|r| is_known_resolution(r)))
        .flatten();
    let (source, target) = resolve_endpoints(
        domain,
        relation_kind,
        resolution.as_deref(),
        raw_source.as_deref(),
        raw_target.as_deref(),
        part.as_deref(),
        RecordFiles::of_row(&row),
        &ctx.module_fact_ids,
    )?;

    acc.imports.record(
        relation_kind,
        source.as_deref(),
        target.as_deref(),
        resolution.as_deref(),
        &part,
    );

    let key = compute_relation_key(
        section,
        &row,
        source.as_deref(),
        target.as_deref(),
        part.as_deref(),
        &mut acc.declarations,
    )?;
    let (relation, evidence_rows) = build_relation_with_evidence(
        section,
        base_kind,
        relation_kind,
        domain.is_some(),
        key,
        row,
        raw_source,
        raw_target,
        source,
        target,
        part,
        ctx,
        locations,
        part_ids,
        index,
    )?;
    acc.relations.push(relation);
    acc.evidence_rows.extend(evidence_rows);
    Ok(())
}

pub(crate) fn published_kind(base_kind: RelationKind, row: &Map<String, Value>) -> RelationKind {
    if base_kind == RelationKind::ImportSite
        && row.get("inferred_receiver").and_then(Value::as_bool) == Some(true)
    {
        RelationKind::InferredReceiver
    } else {
        base_kind
    }
}

pub(crate) struct ImportCoverage {
    import_targets: BTreeMap<String, BTreeSet<String>>,
    partial_modules: BTreeSet<String>,
    complete_parts: BTreeSet<Option<String>>,
}

impl ImportCoverage {
    pub(crate) fn new(complete_parts: BTreeSet<Option<String>>) -> Self {
        Self {
            complete_parts,
            import_targets: BTreeMap::new(),
            partial_modules: BTreeSet::new(),
        }
    }

    pub(crate) fn apply(
        &self,
        topology: &Map<String, Value>,
        ctx: &mut BuiltGraphContext,
    ) -> Result<(), String> {
        update_import_targets(
            topology,
            ctx,
            &self.import_targets,
            &self.partial_modules,
            &self.complete_parts,
        )
    }

    pub(crate) fn record(
        &mut self,
        kind: RelationKind,
        source: Option<&str>,
        target: Option<&str>,
        resolution: Option<&str>,
        part: &Option<String>,
    ) {
        if kind != RelationKind::ImportSite {
            return;
        }
        match (source, target, resolution) {
            (None, _, _) => {
                self.complete_parts.remove(part);
            }
            (Some(s), Some(t), Some("local" | "builtin" | "external")) => {
                self.import_targets
                    .entry(s.to_owned())
                    .or_default()
                    .insert(t.to_owned());
            }
            (Some(s), _, _) => {
                self.partial_modules.insert(s.to_owned());
            }
        }
    }
}

pub(crate) fn collect_part_ids(topology: &Map<String, Value>) -> Option<BTreeSet<String>> {
    if let Some(ids) = topology.get("system_part_ids").and_then(Value::as_array) {
        return Some(
            ids.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
        );
    }
    let parts = array_objs(topology.get("system_parts"));
    if parts.is_empty() {
        None
    } else {
        Some(parts.iter().filter_map(|p| opt_text(p.get("id"))).collect())
    }
}

pub(crate) fn complete_source_parts(topology: &Map<String, Value>) -> BTreeSet<Option<String>> {
    let mut set = BTreeSet::new();
    for cov in array_objs(topology.get("coverage")) {
        if cov
            .get("states")
            .and_then(|s| s.get("source"))
            .and_then(Value::as_str)
            == Some("complete")
        {
            set.insert(opt_text(cov.get("part")));
        }
    }
    set
}

fn cloned_rows(val: Option<&Value>) -> Vec<Map<String, Value>> {
    array_objs(val).into_iter().cloned().collect()
}

pub(crate) fn is_known_resolution(r: &str) -> bool {
    matches!(
        r,
        "external" | "builtin" | "unresolved" | "unknown" | "local"
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "resolve both endpoints in the same part and domain"
)]
pub(crate) fn resolve_endpoints(
    domain: Option<DomainKind>,
    relation_kind: RelationKind,
    resolution: Option<&str>,
    raw_source: Option<&str>,
    raw_target: Option<&str>,
    part: Option<&str>,
    files: RecordFiles<'_>,
    module_fact_ids: &BTreeMap<String, Option<String>>,
) -> Result<(Option<String>, Option<String>), String> {
    let Some(dom) = domain else {
        return Ok((raw_source.map(str::to_owned), raw_target.map(str::to_owned)));
    };
    let source = match (dom, raw_source) {
        (DomainKind::Module, Some(s)) => {
            resolve_observed_module(s, part, files.source, module_fact_ids)?
        }
        (DomainKind::Part, Some(s)) => Some(record_key("part", s, None)?),
        (DomainKind::Component, Some(s)) => Some(record_key("component", s, None)?),
        (_, None) => None,
    };
    let target = if matches!(resolution, Some("external" | "builtin" | "unresolved")) {
        raw_target
            .filter(|s| !s.is_empty())
            .map(|t| record_key("open_module", t, None))
            .transpose()?
    } else if matches!(
        relation_kind,
        RelationKind::ImportSite | RelationKind::InferredReceiver
    ) && resolution == Some("unknown")
    {
        None
    } else if dom == DomainKind::Module {
        match raw_target {
            Some(t) => resolve_observed_module(t, part, files.target, module_fact_ids)?,
            None => None,
        }
    } else {
        match (dom, raw_target.filter(|s| !s.is_empty())) {
            (DomainKind::Part, Some(t)) => Some(record_key("part", t, None)?),
            (DomainKind::Component, Some(t)) => Some(record_key("component", t, None)?),
            _ => None,
        }
    };
    Ok((source, target))
}

pub(crate) fn compute_relation_key(
    section: SectionKind,
    row: &Map<String, Value>,
    source: Option<&str>,
    target: Option<&str>,
    part: Option<&str>,
    declarations: &mut BTreeMap<String, usize>,
) -> Result<String, String> {
    let identity = match section {
        SectionKind::Requires => {
            let content = canonical_map_json(row);
            let digest = sha256_hex(content.as_bytes());
            let occ = *declarations.entry(digest.clone()).or_insert(0);
            *declarations.entry(digest.clone()).or_insert(0) += 1;
            compact_json(&(&digest, occ))?
        }
        _ => opt_text(row.get("id")).unwrap_or_else(|| {
            let s = serde_json::to_string(&source).unwrap_or_else(|_| "null".to_owned());
            let t = serde_json::to_string(&target).unwrap_or_else(|_| "null".to_owned());
            format!("[{s}, {t}]")
        }),
    };
    relation_key(section, identity, part)
}

pub(crate) fn relation_key(
    section: SectionKind,
    mut identity: String,
    part: Option<&str>,
) -> Result<String, String> {
    if let Some(p) = part {
        if section.qualifies_part() {
            identity = compact_json(&(p, identity))?;
        }
    }
    let domain = format!("relation:{}", section.as_str());
    record_key(&domain, &identity, None)
}
