// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Shared relation body normalization, `SectionKind`, and `build_relation_with_evidence`.

use std::collections::BTreeSet;

use archkeel_store::{
    RelationEvidenceRow, RelationKind, RelationResolution, RelationRow, STRIPPED_BODY_FIELDS,
};
use serde_json::{Map, Value};

use super::location_index::{
    array_objs, compact_json, opt_text, record_key, text_or, LocationIndex,
};
use super::metrics::BuiltGraphContext;
use super::origin_sites::EvidenceSite;
use super::relation_records::{build_evidence_sites, resolve_display_names};

const RELATION_EXTRA_STRIP: &[&str] = &[
    "source_name",
    "target_name",
    "source_display_name",
    "target_display_name",
    "source_owner",
    "target_owner",
    "evidence",
    "evidence_ids",
    "source_definition_id",
    "resolution",
    "fact_id",
    "part",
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

pub(crate) fn build_requires_uses(eff: &Value) -> Value {
    let mut uses = Vec::new();
    for entry in array_objs(Some(eff)) {
        let mut u = Map::new();
        u.insert(
            "type".to_owned(),
            Value::String(text_or(entry.get("type_name"), "")),
        );
        u.insert(
            "members".to_owned(),
            entry
                .get("members")
                .cloned()
                .unwrap_or_else(|| Value::Array(Vec::new())),
        );
        if entry.get("projection") == Some(&Value::Bool(true)) {
            u.insert("projection".to_owned(), Value::Bool(true));
        }
        uses.push(Value::Object(u));
    }
    Value::Array(uses)
}

/// The reader restores an observed source file from the module element at the first site.
pub(crate) fn can_reconstruct_source_file(
    relation_kind: RelationKind,
    part: Option<&str>,
    source_module: Option<&str>,
    observed_file: Option<&str>,
    first_path: Option<&str>,
    ctx: &BuiltGraphContext,
) -> bool {
    if !matches!(
        relation_kind,
        RelationKind::Call | RelationKind::ImportSite | RelationKind::InferredReceiver
    ) {
        return false;
    }
    let (Some(path), Some(smod), Some(fid)) = (first_path, source_module, observed_file) else {
        return false;
    };
    if !fid.starts_with("FILE-") {
        return false;
    }
    let Ok(mod_key) = record_key("module", smod, part) else {
        return false;
    };
    ctx.elem_index_by_id_path
        .contains_key(&(mod_key.clone(), path.to_owned()))
        && ctx.module_fact_ids.get(&mod_key).and_then(Option::as_deref) == Some(fid)
}

pub(crate) fn build_relation_body(
    mut body: Map<String, Value>,
    section: SectionKind,
    edge_id: Option<&str>,
    incomplete: bool,
    strip_source_file: bool,
) -> Result<String, String> {
    if section == SectionKind::Requires {
        if let Some(eff) = body.remove("effective_uses") {
            body.insert("uses".to_owned(), build_requires_uses(&eff));
        }
    }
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
    if strip_source_file {
        body.remove("source_file");
    }
    // Preserve explicit three-state `binding_import_id: null` (`Nullable::Null`).
    body.retain(|k, v| !v.is_null() || k == "binding_import_id");
    compact_json(&body)
}

/// One relation before its sites get store locations.
pub(crate) struct RelationParts {
    pub(crate) key: String,
    pub(crate) base_kind: RelationKind,
    pub(crate) kind: RelationKind,
    pub(crate) has_domain: bool,
    pub(crate) raw_source: Option<String>,
    pub(crate) raw_target: Option<String>,
    pub(crate) source: Option<String>,
    pub(crate) target: Option<String>,
    pub(crate) part: Option<String>,
    pub(crate) resolution: Option<RelationResolution>,
    pub(crate) fact_id: Option<String>,
    pub(crate) edge_id: Option<String>,
    pub(crate) count: Option<i64>,
    pub(crate) sites: Vec<EvidenceSite>,
    pub(crate) incomplete: bool,
    pub(crate) body: String,
}

/// The one writer of a relation row and its evidence, for typed and map records.
pub(crate) fn assemble_relation(
    relation: RelationParts,
    ctx: &BuiltGraphContext,
    index: &mut LocationIndex,
) -> Result<(RelationRow, Vec<RelationEvidenceRow>), String> {
    let ev_count = i64::try_from(relation.sites.len()).unwrap_or(i64::MAX);
    let mut primary_loc_id = None;
    let mut evidence_rows = Vec::with_capacity(relation.sites.len());
    for (seq, r) in relation.sites.into_iter().enumerate() {
        let loc_id = index.register_site(&r.path, r.line, r.end_line, r.col)?;
        primary_loc_id.get_or_insert(loc_id);
        evidence_rows.push(RelationEvidenceRow {
            relation_id: relation.key.clone(),
            seq: i64::try_from(seq).unwrap_or(i64::MAX),
            loc_id,
            role: r.role,
            part: r.part,
            evidence_id: r.evidence_id,
        });
    }

    let (source_name, target_name) = resolve_display_names(
        relation.has_domain,
        relation.base_kind,
        relation.raw_source,
        relation.raw_target,
        relation.source.as_deref(),
        relation.target.as_deref(),
        &ctx.elem_meta,
    );

    let row = RelationRow {
        id: relation.key,
        source: relation.source.unwrap_or_default(),
        target: relation.target,
        kind: relation.kind,
        part: relation.part,
        resolution: relation.resolution,
        fact_id: relation.fact_id,
        edge_id: relation.edge_id,
        loc_id: primary_loc_id,
        count: relation.count,
        evidence_count: ev_count,
        origin_incomplete: relation.incomplete,
        source_name,
        target_name,
        body: relation.body,
    };
    Ok((row, evidence_rows))
}

#[expect(
    clippy::too_many_arguments,
    reason = "shared relation row builder for Base and Code stores"
)]
pub(crate) fn build_relation_with_evidence(
    section: SectionKind,
    base_kind: RelationKind,
    relation_kind: RelationKind,
    has_domain: bool,
    key: String,
    row: Map<String, Value>,
    raw_source: Option<String>,
    raw_target: Option<String>,
    source: Option<String>,
    target: Option<String>,
    part: Option<String>,
    ctx: &BuiltGraphContext,
    locations: &Map<String, Value>,
    part_ids: Option<&BTreeSet<String>>,
    index: &mut LocationIndex,
) -> Result<(RelationRow, Vec<RelationEvidenceRow>), String> {
    let (sites, incomplete) = build_evidence_sites(&row, part.as_deref(), locations, part_ids);
    let observed_file = row
        .get("source_file")
        .and_then(Value::as_object)
        .filter(|file| file.get("kind").and_then(Value::as_str) == Some("observed"))
        .and_then(|file| file.get("id"))
        .and_then(Value::as_str);
    let strip_source_file = can_reconstruct_source_file(
        relation_kind,
        part.as_deref(),
        row.get("source_module").and_then(Value::as_str),
        observed_file,
        sites.first().map(|r| r.path.as_str()),
        ctx,
    );

    let resolution = match row.get("resolution") {
        Some(Value::String(word)) => {
            Some(RelationResolution::try_from(word.as_str()).map_err(|error| error.to_string())?)
        }
        None if matches!(section, SectionKind::Requires | SectionKind::Interface) => {
            Some(RelationResolution::Declared)
        }
        None | Some(Value::Null) => None,
        Some(_) => return Err(format!("invalid resolution for {key}")),
    };
    let fact_id = opt_text(row.get("fact_id"));
    let edge_id = matches!(
        section,
        SectionKind::ModuleImport | SectionKind::ComponentImport
    )
    .then(|| opt_text(row.get("id")))
    .flatten()
    .or_else(|| opt_text(row.get("edge_id")));
    let count = relation_count(section, &row);
    let body = build_relation_body(
        row,
        section,
        edge_id.as_deref(),
        incomplete,
        strip_source_file,
    )?;

    assemble_relation(
        RelationParts {
            key,
            base_kind,
            kind: relation_kind,
            has_domain,
            raw_source,
            raw_target,
            source,
            target,
            part,
            resolution,
            fact_id,
            edge_id,
            count,
            sites,
            incomplete,
            body,
        },
        ctx,
        index,
    )
}

fn relation_count(section: SectionKind, row: &Map<String, Value>) -> Option<i64> {
    let count = row.get("count").and_then(Value::as_i64);
    if section == SectionKind::ComponentImport {
        count
    } else {
        Some(count.unwrap_or(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn component_count_preserves_unknown_and_sites_default_to_one() {
        for (value, expected) in [
            (json!({}), None),
            (json!({"count": null}), None),
            (json!({"count": 0}), Some(0)),
            (json!({"count": 4}), Some(4)),
        ] {
            assert_eq!(
                relation_count(SectionKind::ComponentImport, value.as_object().unwrap()),
                expected
            );
        }
        for section in [
            SectionKind::Call,
            SectionKind::ImportSite,
            SectionKind::ModuleImport,
        ] {
            assert_eq!(relation_count(section, &Map::new()), Some(1));
        }
    }
}
