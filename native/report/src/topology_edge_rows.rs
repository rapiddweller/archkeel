// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Give topology edge rows stable IDs and bound their citations.

use std::collections::BTreeMap;

use archkeel_facts::identity::{stable_id, Part};
use serde::Serialize;

use super::{Bucket, Edge, EdgeFact, MAX_EVIDENCE};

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
                source,
                target,
                resolution,
                target_file,
                count: bucket.count,
                evidence_total: bucket.evidence.len(),
                evidence: bucket.evidence.into_iter().take(MAX_EVIDENCE).collect(),
                facts_truncated: bucket.facts.len() > MAX_EVIDENCE,
                facts: bucket
                    .facts
                    .into_iter()
                    .take(MAX_EVIDENCE)
                    .map(|id| EdgeFact { id, part: None })
                    .collect(),
                rules: bucket.rules,
            }
        })
        .collect()
}
