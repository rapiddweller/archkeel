// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The evidence rows of one inventory: each place has one row.
use archkeel_facts::envelope::Evidence;
use archkeel_facts::ids::EvidenceId;
use std::collections::BTreeMap;

pub(super) fn cite(sites: &mut BTreeMap<String, Evidence>, evidence: Evidence) -> EvidenceId {
    let id = evidence.id.clone();
    sites.entry(id.as_str().to_owned()).or_insert(evidence);
    id
}
