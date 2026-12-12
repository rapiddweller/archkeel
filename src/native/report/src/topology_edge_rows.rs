// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Give topology edge rows stable IDs and bound their citations.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::{
    envelope::Target,
    identity::{stable_id, Part},
};
use archkeel_model::{Import, Resolved};
use serde::Serialize;

pub(super) const MAX_EVIDENCE: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, schemars::JsonSchema)]
pub(super) struct Location {
    pub(super) path: String,
    pub(super) line: i64,
    pub(super) evidence_id: String,
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Serialize, schemars::JsonSchema)]
pub(super) struct EdgeFact {
    pub(super) id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) part: Option<String>,
}

#[derive(Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum OriginProvenance {
    Compiler,
}

#[derive(Serialize, schemars::JsonSchema)]
pub(super) struct OriginFact {
    pub(super) id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) part: Option<String>,
    pub(super) provenance: OriginProvenance,
    pub(super) evidence_ids: Vec<String>,
}

#[derive(Serialize, schemars::JsonSchema)]
pub(super) struct Edge {
    pub(super) id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) part: Option<String>,
    pub(super) source: String,
    pub(super) target: String,
    pub(super) resolution: Resolution,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String")]
    pub(super) target_file: Option<String>,
    pub(super) count: usize,
    pub(super) evidence: Vec<Location>,
    pub(super) evidence_total: usize,
    pub(super) facts: Vec<EdgeFact>,
    pub(super) facts_truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) origin_facts: Option<Vec<OriginFact>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) origin_facts_complete: Option<bool>,
    pub(super) rules: BTreeSet<String>,
}

#[derive(Default)]
pub(super) struct Bucket {
    pub(super) count: usize,
    pub(super) evidence: BTreeSet<Location>,
    pub(super) evidence_ids: BTreeSet<String>,
    pub(super) facts: BTreeMap<String, Option<String>>,
    pub(super) parts_required: bool,
    pub(super) origin_unknown: bool,
    pub(super) origins: Option<BTreeMap<String, Vec<String>>>,
    pub(super) origins_complete: Option<bool>,
    pub(super) rules: BTreeSet<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum Resolution {
    Builtin,
    External,
    Resolved,
    Unresolved,
}

impl Resolution {
    fn word(self) -> &'static str {
        match self {
            Self::Resolved => "resolved",
            Self::External => "external",
            Self::Builtin => "builtin",
            Self::Unresolved => "unresolved",
        }
    }
}

pub(super) type Key = (String, String, Resolution, Option<String>);

pub(super) fn observed_target<'a>(
    import: &'a Import,
    target: Option<&'a Target>,
    written_sites: bool,
) -> Option<(&'a str, Resolution, Option<&'a str>)> {
    if written_sites {
        // The graph uses compiler sites instead of collector imports for this profile.
        let resolution = match import.resolved() {
            Resolved::Local => Resolution::Resolved,
            Resolved::External(_) => Resolution::External,
            Resolved::Builtin => Resolution::Builtin,
        };
        return Some((import.target_module(), resolution, None));
    }
    match target? {
        Target::Local { file, module, .. } => {
            Some((module.as_str(), Resolution::Resolved, Some(file)))
        }
        Target::External { .. } => Some((import.target_module(), Resolution::External, None)),
        Target::Builtin { name, .. } => Some((name.as_str(), Resolution::Builtin, None)),
        Target::Unresolved { .. } => None,
    }
}

pub(super) fn finish(buckets: BTreeMap<Key, Bucket>, level: &str) -> Vec<Edge> {
    buckets
        .into_iter()
        .map(|((source, target, resolution, target_file), bucket)| {
            let identity = [
                Part::Text(level),
                Part::Text(&source),
                Part::Text(&target),
                Part::Text(resolution.word()),
                Part::Text(target_file.as_deref().unwrap_or_default()),
            ];
            let fields = if target_file.is_some() {
                identity.as_slice()
            } else {
                &identity[..4]
            };
            Edge {
                id: stable_id("EDGE", fields),
                part: None,
                source,
                target,
                resolution,
                target_file,
                count: bucket.count,
                evidence_total: bucket.evidence_ids.len(),
                evidence: bucket.evidence.into_iter().take(MAX_EVIDENCE).collect(),
                facts_truncated: bucket.facts.len() > MAX_EVIDENCE,
                origin_facts_complete: bucket.origins_complete.map(|complete| {
                    complete
                        && !bucket.origin_unknown
                        && (!bucket.parts_required || bucket.facts.len() <= MAX_EVIDENCE)
                }),
                origin_facts: bucket.origins.map(|origins| {
                    origins
                        .into_iter()
                        .map(|(id, evidence_ids)| OriginFact {
                            part: bucket.facts.get(&id).cloned().flatten(),
                            id,
                            provenance: OriginProvenance::Compiler,
                            evidence_ids,
                        })
                        .collect()
                }),
                facts: bucket
                    .facts
                    .into_iter()
                    .take(MAX_EVIDENCE)
                    .map(|(id, part)| EdgeFact { id, part })
                    .collect(),
                rules: bucket.rules,
            }
        })
        .collect()
}
