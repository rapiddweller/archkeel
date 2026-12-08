// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The evidence of a system of several profiles belongs to each profile (AD-3405). A rule reads the graph of the
//! profiles of the modules that it ranges over, never the union, which holds only the topology.

use archkeel_model::{Graph, Model};

/// True when `module` belongs to the profile of `evidence`. A graph of one profile holds every module.
pub(crate) fn in_profile(model: &Model, evidence: &Graph, module: &str) -> bool {
    !model.graph().is_mixed()
        || model.graph().profile_of(module) == Some(evidence.settings().profile_name())
}
