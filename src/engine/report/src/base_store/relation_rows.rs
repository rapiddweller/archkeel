// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Relation and relation-evidence projection matching Python `relation_publish.py`.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::identity::sha256_hex;
use archkeel_store::{RelationEvidenceRow, RelationRow, STRIPPED_BODY_FIELDS};
use serde_json::{Map, Value};

use super::location_index::{
    array_objs, canonical_map_json, compact_json, opt_text, record_key, LocationIndex,
};
use super::metrics::{resolve_module_endpoint, BuiltGraphContext};
use super::relation_records::{
    build_call_rows, build_import_site_rows, build_relation_with_evidence, build_requires_uses,
    build_source_call_rows, update_import_targets,
};

const RELATION_EXTRA_STRIP: &[&str] = &[
    "source_name",
    "target_name",
    "source_display_name",
    "target_display_name",
    "source_owner",
    "target_owner",
    "evidence",
    "evidence_ids",
    "source_file",
    "source_definition_id",
    "target_definition_id",
    "candidates",
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SectionKind {
    Call,
    SourceCall,
    ImportSite,
    Interface,
    ModuleImport,
    ComponentImport,
    Requires,
}

impl SectionKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Call => "call",
            Self::SourceCall => "source_call",
            Self::ImportSite => "import_site",
            Self::Interface => "interface",
            Self::ModuleImport => "module_import",
            Self::ComponentImport => "component_import",
            Self::Requires => "requires",
        }
    }

    pub(crate) fn qualifies_part(self) -> bool {
        matches!(
            self,
            Self::ModuleImport | Self::ComponentImport | Self::ImportSite | Self::Call
        )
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
    &'static str,
    Option<DomainKind>,
    Vec<Map<String, Value>>,
);

struct RelationAcc {
    declarations: BTreeMap<String, usize>,
    import_targets: BTreeMap<String, BTreeSet<String>>,
    partial_modules: BTreeSet<String>,
    complete_parts: BTreeSet<Option<String>>,
    relations: Vec<RelationRow>,
    evidence_rows: Vec<RelationEvidenceRow>,
}

pub(crate) fn build_relations(
    topology: &Map<String, Value>,
    ctx: &mut BuiltGraphContext,
    index: &mut LocationIndex,
) -> Result<(Vec<RelationRow>, Vec<RelationEvidenceRow>), String> {
    let locations = topology
        .get("locations")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let part_ids = collect_part_ids(topology);
    let mut acc = RelationAcc {
        declarations: BTreeMap::new(),
        import_targets: BTreeMap::new(),
        partial_modules: BTreeSet::new(),
        complete_parts: complete_source_parts(topology),
        relations: Vec::new(),
        evidence_rows: Vec::new(),
    };

    for (section, base_kind, domain, rows) in collect_sections(topology, ctx, &locations)? {
        for row in rows {
            process_relation_row(
                section,
                base_kind,
                domain,
                row,
                ctx,
                &locations,
                part_ids.as_ref(),
                index,
                &mut acc,
            )?;
        }
    }

    update_import_targets(
        topology,
        ctx,
        &acc.import_targets,
        &acc.partial_modules,
        &acc.complete_parts,
    )?;
    Ok((acc.relations, acc.evidence_rows))
}

fn collect_sections(
    topology: &Map<String, Value>,
    ctx: &BuiltGraphContext,
    locations: &Map<String, Value>,
) -> Result<Vec<SectionGroup>, String> {
    Ok(vec![
        (
            SectionKind::Call,
            "call",
            None,
            build_call_rows(topology, ctx, locations)?,
        ),
        (
            SectionKind::SourceCall,
            "source_call",
            Some(DomainKind::Module),
            build_source_call_rows(topology, locations)?,
        ),
        (
            SectionKind::ImportSite,
            "import_site",
            Some(DomainKind::Module),
            build_import_site_rows(topology),
        ),
        (
            SectionKind::Interface,
            "interface",
            Some(DomainKind::Part),
            cloned_rows(topology.get("interfaces")),
        ),
        (
            SectionKind::ModuleImport,
            "import",
            Some(DomainKind::Module),
            cloned_rows(topology.get("edges")),
        ),
        (
            SectionKind::ComponentImport,
            "import",
            Some(DomainKind::Component),
            cloned_rows(topology.get("component_edges")),
        ),
        (
            SectionKind::Requires,
            "requires",
            Some(DomainKind::Component),
            cloned_rows(topology.get("requires")),
        ),
    ])
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal row emitter preserving relation_publish.py"
)]
fn process_relation_row(
    section: SectionKind,
    base_kind: &str,
    domain: Option<DomainKind>,
    row: Map<String, Value>,
    ctx: &BuiltGraphContext,
    locations: &Map<String, Value>,
    part_ids: Option<&BTreeSet<String>>,
    index: &mut LocationIndex,
    acc: &mut RelationAcc,
) -> Result<(), String> {
    let relation_kind = if base_kind == "import_site"
        && row.get("inferred_receiver").and_then(Value::as_bool) == Some(true)
    {
        "inferred_receiver"
    } else {
        base_kind
    };
    let raw_source = opt_text(row.get("source"));
    let raw_target = opt_text(row.get("target"));
    let part = opt_text(row.get("part"));
    let resolution = matches!(base_kind, "import" | "import_site")
        .then(|| opt_text(row.get("resolution")).filter(|r| is_known_resolution(r)))
        .flatten();
    let (source, target) = resolve_endpoints(
        domain,
        relation_kind,
        resolution.as_deref(),
        raw_source.as_deref(),
        raw_target.as_deref(),
        part.as_deref(),
        row.get("source_file"),
        row.get("target_file"),
        &ctx.module_fact_ids,
    )?;

    if relation_kind == "import_site" {
        record_import_target_coverage(
            source.as_deref(),
            target.as_deref(),
            resolution.as_deref(),
            &part,
            acc,
        );
    }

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
        &row,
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

fn record_import_target_coverage(
    source: Option<&str>,
    target: Option<&str>,
    resolution: Option<&str>,
    part: &Option<String>,
    acc: &mut RelationAcc,
) {
    match (source, target, resolution) {
        (None, _, _) => {
            acc.complete_parts.remove(part);
        }
        (Some(s), Some(t), Some("local" | "builtin" | "external")) => {
            acc.import_targets
                .entry(s.to_owned())
                .or_default()
                .insert(t.to_owned());
        }
        (Some(s), _, _) => {
            acc.partial_modules.insert(s.to_owned());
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
    reason = "endpoint mapper matching relation_publish.py"
)]
pub(crate) fn resolve_endpoints(
    domain: Option<DomainKind>,
    relation_kind: &str,
    resolution: Option<&str>,
    raw_source: Option<&str>,
    raw_target: Option<&str>,
    part: Option<&str>,
    source_file: Option<&Value>,
    target_file: Option<&Value>,
    module_fact_ids: &BTreeMap<String, Option<String>>,
) -> Result<(Option<String>, Option<String>), String> {
    let Some(dom) = domain else {
        return Ok((raw_source.map(str::to_owned), raw_target.map(str::to_owned)));
    };
    let source = match (dom, raw_source) {
        (DomainKind::Module, Some(s)) => {
            resolve_module_endpoint(s, part, source_file, module_fact_ids)?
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
    } else if matches!(relation_kind, "import_site" | "inferred_receiver")
        && resolution == Some("unknown")
    {
        None
    } else if dom == DomainKind::Module {
        match raw_target {
            Some(t) => resolve_module_endpoint(t, part, target_file, module_fact_ids)?,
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
    let mut identity = match section {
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
    if let Some(p) = part {
        if section.qualifies_part() {
            identity = compact_json(&(p, identity))?;
        }
    }
    let domain = format!("relation:{}", section.as_str());
    record_key(&domain, &identity, None)
}

pub(crate) fn build_relation_body(
    row: &Map<String, Value>,
    section: SectionKind,
    edge_id: Option<&str>,
    incomplete: bool,
) -> Result<String, String> {
    let mut body = row.clone();
    if section == SectionKind::Requires {
        if let Some(eff) = body.remove("effective_uses") {
            body.insert("uses".to_owned(), build_requires_uses(&eff));
        }
    }
    body.entry("resolution".to_owned())
        .or_insert_with(|| Value::String("declared".to_owned()));
    if let Some(eid) = edge_id {
        body.insert("edge_id".to_owned(), Value::String(eid.to_owned()));
    }
    if incomplete {
        body.insert("origin_evidence_incomplete".to_owned(), Value::Bool(true));
    }
    for field in STRIPPED_BODY_FIELDS
        .iter()
        .chain(RELATION_EXTRA_STRIP.iter())
    {
        body.remove(*field);
    }
    body.retain(|_, v| !v.is_null());
    compact_json(&body)
}
