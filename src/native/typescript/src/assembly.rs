// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

//! Admit the written assembly manifest and turn compiler observations into facts.

use archkeel_facts::envelope::Evidence;
use archkeel_facts::identity::{inside, module_identity};
use archkeel_facts::{GapFact, Record};
use archkeel_snapshot::Snapshot;
use archkeel_snapshot::paths::normpath;
use serde::Deserialize;

use crate::runtime::{self, Effect};

pub(crate) struct ManifestInput {
    pub(crate) digest: String,
    pub(crate) manifest: Manifest,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Manifest {
    pub(crate) artifact: String,
    pub(crate) prefix: String,
    pub(crate) separator: String,
    pub(crate) suffix: String,
    pub(crate) parts: Vec<String>,
}

fn safe_path(path: &str) -> bool {
    !path.contains('\0') && path != "." && inside(path) && normpath(path) == path
}

pub(crate) fn manifest(snapshot: &mut Snapshot, path: &str) -> Option<ManifestInput> {
    if !safe_path(path) {
        return None;
    }
    let manifest: Manifest = serde_json::from_slice(&snapshot.capture(path)?).ok()?;
    if !safe_path(&manifest.artifact)
        || manifest.parts.is_empty()
        || manifest.parts.iter().any(|part| !safe_path(part))
    {
        return None;
    }
    Some(ManifestInput {
        digest: snapshot.input_digest(path)?.to_owned(),
        manifest,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Assembly {
    pub(crate) complete: bool,
    pub(crate) fragments: std::collections::BTreeMap<String, Fragment>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fragment {
    pub(crate) standalone: bool,
    effects: Vec<Effect>,
}

impl Assembly {
    pub(crate) fn record_effects(
        &self,
        namespace: &str,
        evidence: &mut Vec<Evidence>,
        gaps: &mut Vec<Record<GapFact>>,
    ) {
        let reason = if self.complete {
            "Runtime dispatch coverage for the assembled context is incomplete"
        } else {
            "The declared assembly context is incomplete"
        };
        gaps.push(Record::unknown_gap(reason, None, "", runtime::runtime_gap(reason, "", None)).1);
        for (path, fragment) in &self.fragments {
            if let Ok(module) = module_identity(namespace, path) {
                runtime::record_effects(&fragment.effects, &module, evidence, gaps);
            }
        }
    }
}
