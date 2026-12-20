// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Shared lookup types for signature and call evidence.

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::Evidence;
use archkeel_facts::ids::EvidenceId;

pub(super) type EvidenceIndex<'a> = HashMap<&'a EvidenceId, &'a Evidence>;
pub(super) type Files<'a> = HashMap<&'a str, HashSet<&'a str>>;

pub(super) fn owns_file(files: &Files<'_>, module: &str, path: &str) -> bool {
    files.get(module).is_some_and(|paths| paths.contains(path))
}
