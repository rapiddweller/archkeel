// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Builds the import rows that a declaration supplies.

use std::collections::HashMap;

use archkeel_contract::TrojanHorseReach as Declaration;
use archkeel_facts::envelope::FileFact;
use archkeel_facts::identity::{stable_id, Part};
use archkeel_facts::profile_traits::AnalysisCapabilities;

use crate::door_match::TrojanHorse;
use crate::imports::{Import, Naming, Published, Resolved};
use crate::ownership::in_scope;

pub(super) fn files_below<'a>(files: &HashMap<&'a str, &FileFact>, prefix: &str) -> Vec<&'a str> {
    let mut names: Vec<&str> = files
        .keys()
        .copied()
        .filter(|module| in_scope(module, prefix))
        .collect();
    names.sort_unstable();
    names
}

pub(super) fn local_edges(imports: &[Import]) -> Vec<(String, String)> {
    imports
        .iter()
        .filter(|import| import.resolved() == &Resolved::Local)
        .map(|import| (import.target_module().to_owned(), import.id().to_owned()))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// The declared import from the module of the trojan horse to `target`: a call that may run, with no
/// known name, cited by the evidence of the trojan horse site.
pub(super) fn declared(
    declaration: &Declaration,
    horse: &TrojanHorse<'_>,
    (source_package, target, target_package): (&str, &str, &str),
    resolved: Resolved,
    analysis: AnalysisCapabilities,
) -> Import {
    let id = stable_id(
        "DECLARED",
        &[
            Part::Text(declaration.id().as_text()),
            Part::Text(horse.module),
            Part::Text(target),
        ],
    );
    let mut evidence = horse.evidence.clone();
    evidence.sort_unstable();
    Import {
        origin_part: None,
        id,
        declared: true,
        source_module: horse.module.to_owned(),
        target_module: target.to_owned(),
        source_package: source_package.to_owned(),
        target_package: target_package.to_owned(),
        under_type_checking: false,
        symbol: None,
        symbols_known: false,
        inferred_receiver: false,
        call_form: true,
        call_by_name: true,
        published: Published::complete(false),
        relative: false,
        naming: Naming::declared(&resolved, analysis),
        resolved,
        evidence,
        unbound_type: false,
        selected_impl: false,
        reexport: false,
    }
}
