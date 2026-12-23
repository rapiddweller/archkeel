// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The one builder of an import site relation, for Base and Code stores.

use std::collections::BTreeMap;

use archkeel_store::{RelationKind, RelationResolution};
use serde_json::Value;

use super::metrics::{BuiltGraphContext, SourceFile};
use super::origin_sites::evidence_sites;
use super::relation_body::{
    build_relation_body, can_reconstruct_source_file, RelationParts, SectionKind,
};
use super::relation_rows::{relation_key, resolve_endpoints, DomainKind, RecordFiles};
use crate::explorer::{FileReference, Import};
use crate::location::Location;

/// The endpoints of one import, which coverage and file counts need before any row is built.
pub(crate) struct ImportEnds {
    pub(crate) kind: RelationKind,
    pub(crate) source: Option<String>,
    pub(crate) target: Option<String>,
}

pub(crate) fn import_ends(
    record: &Import,
    scope: Option<&str>,
    ctx: &BuiltGraphContext,
) -> Result<ImportEnds, String> {
    let kind = if record.inferred_receiver {
        RelationKind::InferredReceiver
    } else {
        RelationKind::ImportSite
    };
    let (source, target) = resolve_endpoints(
        Some(DomainKind::Module),
        kind,
        Some(record.resolution),
        Some(&record.source_module),
        Some(&record.target_module),
        scope,
        RecordFiles {
            source: SourceFile::of(Some(&record.source_file)),
            target: SourceFile::of(record.target_file.as_ref()),
        },
        &ctx.module_fact_ids,
    )?;
    Ok(ImportEnds {
        kind,
        source,
        target,
    })
}

pub(crate) fn import_key(record: &Import, scope: Option<&str>) -> Result<String, String> {
    relation_key(
        SectionKind::ImportSite,
        record.id.as_str().to_owned(),
        scope,
    )
}

pub(crate) fn import_parts(
    record: &Import,
    ends: ImportEnds,
    key: String,
    scope: Option<&str>,
    ctx: &BuiltGraphContext,
    locations: &BTreeMap<String, Location>,
) -> Result<RelationParts, String> {
    let sites = evidence_sites(
        record.evidence_ids.iter().map(|id| (id.as_str(), None)),
        scope,
        locations,
    );
    let observed_file = match &record.source_file {
        FileReference::Observed { id } => Some(id.as_str()),
        FileReference::NotObserved | FileReference::Ambiguous => None,
    };
    let stored_in_element = can_reconstruct_source_file(
        ends.kind,
        scope,
        Some(&record.source_module),
        observed_file,
        sites.first().map(|site| site.path.as_str()),
        ctx,
    );
    let Value::Object(body) = serde_json::to_value(record).map_err(|error| error.to_string())?
    else {
        return Err("an import record is not an object".to_owned());
    };
    let resolution =
        RelationResolution::try_from(record.resolution).map_err(|error| error.to_string())?;
    Ok(RelationParts {
        key,
        base_kind: RelationKind::ImportSite,
        kind: ends.kind,
        has_domain: true,
        raw_source: Some(record.source_module.clone()),
        raw_target: Some(record.target_module.clone()),
        source: ends.source,
        target: ends.target,
        part: scope.map(str::to_owned),
        resolution: Some(resolution),
        fact_id: Some(record.id.as_str().to_owned()),
        edge_id: None,
        count: Some(1),
        sites,
        incomplete: false,
        body: build_relation_body(
            body,
            SectionKind::ImportSite,
            None,
            false,
            stored_in_element,
        )?,
    })
}
