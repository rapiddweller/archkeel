// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Join public names to source declarations across compiler configurations.

use std::collections::BTreeMap;

use archkeel_facts::door::{Binding, UnresolvedCause, Use, WrittenSites};
use archkeel_facts::ids::FactId;
use archkeel_facts::type_shape::Unproven;

#[derive(Debug)]
pub(crate) struct Conflict {
    pub(crate) cause: Unproven,
    pub(crate) builds: Vec<String>,
    pub(crate) definitions: Vec<FactId>,
}

#[derive(Debug, Default)]
pub(crate) struct Publications {
    pub(crate) names: BTreeMap<String, Result<FactId, Conflict>>,
    pub(crate) unbuilt: BTreeMap<String, Vec<String>>,
}

impl Publications {
    pub(super) fn read(facts: &WrittenSites) -> Self {
        let mut index = Self::default();
        let mut groups = BTreeMap::new();
        for site in facts.configurations.iter().flat_map(|config| &config.sites) {
            if site.used == Use::Unresolved(UnresolvedCause::OutsideConfiguration) {
                index
                    .unbuilt
                    .entry(site.source.clone())
                    .or_default()
                    .push(site.evidence.clone());
            }
        }
        let rows = facts
            .configurations
            .iter()
            .enumerate()
            .flat_map(|(build, config)| config.bindings.iter().map(move |row| (build, row)));
        for (_, row) in rows
            .clone()
            .filter(|(_, row)| row.reexport_definition.is_some())
        {
            groups
                .entry((&row.module, &row.name))
                .or_insert_with(Vec::new);
        }
        for (build, row) in rows {
            if let Some(group) = groups.get_mut(&(&row.module, &row.name)) {
                group.push((build, row));
            }
        }
        for ((module, name), rows) in groups {
            let result = resolve(facts, &rows).map_err(|cause| Conflict {
                cause,
                builds: facts
                    .configurations
                    .iter()
                    .map(|config| config.name.clone())
                    .collect(),
                definitions: rows
                    .iter()
                    .filter_map(|(_, row)| row.reexport_definition.as_ref()?.as_ref().ok().cloned())
                    .collect(),
            });
            index.names.insert(format!("{module}:{name}"), result);
        }
        index
    }
}

fn resolve(facts: &WrittenSites, rows: &[(usize, &Binding)]) -> Result<FactId, Unproven> {
    if !facts.complete || facts.unavailable.is_some() {
        return Err(Unproven::MissingCompilerEvidence);
    }
    let mut previous = None;
    let mut definition = None;
    let mut builds = 0;
    for &(build, row) in rows {
        let identity = row
            .original_identity
            .as_deref()
            .filter(|id| row.exposed && !id.is_empty())
            .ok_or(Unproven::MissingCompilerEvidence)?;
        let id = row
            .reexport_definition
            .as_ref()
            .ok_or(Unproven::NotSole)?
            .as_ref()
            .map_err(|cause| *cause)?;
        // The crate hash changes between builds. Only the source declaration spans builds.
        if definition.is_some_and(|known| known != id) {
            return Err(Unproven::NotSole);
        }
        if builds == build {
            builds += 1;
            previous = Some(identity);
        } else if builds != build + 1 || previous != Some(identity) {
            return Err(Unproven::NotSole);
        }
        definition = Some(id);
    }
    definition
        .filter(|_| builds == facts.configurations.len())
        .cloned()
        .ok_or(Unproven::MissingCompilerEvidence)
}
