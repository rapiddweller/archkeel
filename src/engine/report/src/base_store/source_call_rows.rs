// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The one builder of a source call relation, for Base and Code stores.

use std::collections::BTreeMap;

use archkeel_facts::envelope::SourceCallCandidate;
use archkeel_store::{RelationKind, RelationResolution};
use serde_json::Value;

use super::location_index::compact_json;
use super::metrics::BuiltGraphContext;
use super::origin_sites::evidence_sites;
use super::relation_body::{build_relation_body, RelationParts, SectionKind};
use super::relation_rows::{relation_key, resolve_endpoints, DomainKind, RecordFiles};
use crate::location::Location;

pub(crate) fn source_call_parts(
    record: &SourceCallCandidate,
    scope: Option<&str>,
    ctx: &BuiltGraphContext,
    locations: &BTreeMap<String, Location>,
) -> Result<RelationParts, String> {
    let site = record.call_evidence.as_str();
    let declaration = record.declaration_evidence.as_str();
    let identity = format!(
        "[\"source_call\", {}, {}, {}]",
        compact_json(&scope)?,
        compact_json(site)?,
        compact_json(declaration)?
    );
    let (source, target) = resolve_endpoints(
        Some(DomainKind::Module),
        RelationKind::SourceCall,
        None,
        Some(&record.source_module),
        Some(&record.target_module),
        scope,
        RecordFiles::default(),
        &ctx.module_fact_ids,
    )?;
    let sites = evidence_sites(
        [
            (site, Some("call_site")),
            (declaration, Some("declaration")),
        ],
        scope,
        locations,
    );
    let Value::Object(mut body) =
        serde_json::to_value(record).map_err(|error| error.to_string())?
    else {
        return Err("a source call candidate is not an object".to_owned());
    };
    body.insert(
        "declaration".to_owned(),
        Value::String(record.target.clone()),
    );
    Ok(RelationParts {
        key: relation_key(SectionKind::SourceCall, identity, scope)?,
        base_kind: RelationKind::SourceCall,
        kind: RelationKind::SourceCall,
        has_domain: true,
        raw_source: Some(record.source_module.clone()),
        raw_target: Some(record.target_module.clone()),
        source,
        target,
        part: scope.map(str::to_owned),
        resolution: Some(RelationResolution::Candidate),
        fact_id: None,
        edge_id: None,
        count: Some(1),
        sites,
        incomplete: false,
        body: build_relation_body(body, SectionKind::SourceCall, None, false, false)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn missing_declaration_does_not_create_a_source_site() {
        let record: SourceCallCandidate = serde_json::from_value(json!({
            "source_module": "app", "target_module": "lib", "target": "lib.run",
            "expression": "run", "call_evidence": "call",
            "declaration_evidence": "missing", "call_id": "SITE-1",
            "declaration_id": "SYM-1", "trust": "linked", "binding": {"kind": "module"}
        }))
        .expect("candidate");
        let locations = BTreeMap::from([(
            "call".to_owned(),
            Location {
                path: "app.py".to_owned(),
                line: 4,
                ..Location::default()
            },
        )]);
        let ctx = BuiltGraphContext {
            elements: Vec::new(),
            elem_meta: BTreeMap::new(),
            elem_index_by_id_path: BTreeMap::new(),
            module_fact_ids: BTreeMap::new(),
        };
        let parts = source_call_parts(&record, None, &ctx, &locations).expect("parts");
        assert_eq!(parts.resolution, Some(RelationResolution::Candidate));
        let [site] = parts.sites.as_slice() else {
            panic!("one site");
        };
        assert_eq!(site.role.as_deref(), Some("call_site"));
    }
}
