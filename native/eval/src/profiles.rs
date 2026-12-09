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

/// True when the source and the target of a dependency rule lie in different profiles: only a declared edge joins
/// them, so the code cannot decide the rule.
pub(crate) fn crosses_profiles(
    model: &Model,
    rule: &archkeel_contract::ForbiddenDependency,
) -> bool {
    let graph = model.graph();
    let profiles = |side: &str| -> Vec<&str> {
        graph
            .evidence_under(side)
            .iter()
            .map(|evidence| evidence.settings().profile_name())
            .collect()
    };
    let (source, target) = (
        profiles(rule.source().as_text()),
        profiles(rule.target().as_text()),
    );
    graph.is_mixed() && source.iter().any(|from| target.iter().any(|to| from != to))
}
