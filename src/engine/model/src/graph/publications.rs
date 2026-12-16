// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Join public names to source declarations across compiler configurations.

use std::collections::BTreeMap;

use archkeel_facts::door::{Binding, UnresolvedCause, Use};
use archkeel_facts::ids::FactId;
use archkeel_facts::type_shape::Unproven;

use crate::imports::Import;

#[derive(Debug)]
pub(super) struct Configuration {
    pub(super) name: String,
    pub(super) bindings: Vec<Binding>,
    pub(super) sites: Vec<(Use, Vec<Import>)>,
}

impl Configuration {
    pub(super) fn sites(&self) -> impl Iterator<Item = (&Use, &[Import])> {
        self.sites
            .iter()
            .map(|(used, imports)| (used, imports.as_slice()))
    }
}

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
    pub(super) fn read(configurations: &[Configuration], complete: bool) -> Self {
        let mut index = Self::default();
        let mut groups = BTreeMap::new();
        let unbuilt = configurations
            .iter()
            .flat_map(Configuration::sites)
            .filter(|(used, _)| **used == Use::Unresolved(UnresolvedCause::OutsideConfiguration))
            .flat_map(|(_, imports)| imports);
        for site in unbuilt {
            index
                .unbuilt
                .entry(site.source_module().to_owned())
                .or_default()
                .extend_from_slice(site.evidence());
        }
        let rows = configurations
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
            let result = resolve(complete, configurations.len(), &rows).map_err(|cause| Conflict {
                cause,
                builds: configurations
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

fn resolve(
    complete: bool,
    expected: usize,
    rows: &[(usize, &Binding)],
) -> Result<FactId, Unproven> {
    if !complete {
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
        .filter(|_| builds == expected)
        .cloned()
        .ok_or(Unproven::MissingCompilerEvidence)
}
