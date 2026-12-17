// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Explicit part provenance of the existing joined graph.

use std::collections::BTreeMap;

use super::{Graph, Origin};
use archkeel_facts::envelope::{Facts, Target};

pub(super) fn identities<'a>(ids: impl Iterator<Item = &'a str>) -> BTreeMap<String, Origin> {
    let mut result = BTreeMap::new();
    for id in ids {
        result
            .entry(id.to_owned())
            .and_modify(|value| *value = Origin::Unknown)
            .or_insert(Origin::Unbound);
    }
    result
}

pub(super) fn indexes(
    facts: &archkeel_facts::envelope::Facts,
    imports: &[crate::imports::Import],
) -> (BTreeMap<String, Origin>, BTreeMap<String, Origin>) {
    let imports = identities(
        imports
            .iter()
            .filter(|row| !row.declared())
            .map(|row| row.id()),
    );
    let evidence = identities(facts.evidence.iter().map(|row| row.id.as_str()));
    (imports, evidence)
}

pub(super) fn source_targets(facts: &Facts) -> BTreeMap<String, Option<Target>> {
    let mut targets = BTreeMap::new();
    for target in &facts.imports {
        targets
            .entry(target.import_id().as_str().to_owned())
            .and_modify(|known| *known = None)
            .or_insert_with(|| Some(target.clone()));
    }
    targets
}

pub(super) fn join_targets<'a>(
    maps: impl Iterator<Item = &'a BTreeMap<(String, String), Option<Target>>>,
) -> BTreeMap<(String, String), Option<Target>> {
    let mut joined = BTreeMap::new();
    for (id, target) in maps.flat_map(|map| map.iter()) {
        joined
            .entry(id.clone())
            .and_modify(|known| *known = None)
            .or_insert_with(|| target.clone());
    }
    joined
}

pub(super) fn join_origins<'a>(
    maps: impl Iterator<Item = &'a BTreeMap<String, Origin>>,
) -> BTreeMap<String, Origin> {
    let mut joined = BTreeMap::new();
    for (id, origin) in maps.flat_map(|map| map.iter()) {
        joined
            .entry(id.clone())
            .and_modify(|value| *value = Origin::Unknown)
            .or_insert_with(|| origin.clone());
    }
    joined
}

type JoinedOrigins = (
    BTreeMap<(String, String), Option<Target>>,
    BTreeMap<String, Origin>,
    BTreeMap<String, Origin>,
);

pub(super) fn join_graphs(graphs: &[Graph]) -> JoinedOrigins {
    (
        join_targets(graphs.iter().map(|graph| &graph.origin_targets)),
        join_origins(graphs.iter().map(|graph| &graph.import_parts)),
        join_origins(graphs.iter().map(|graph| &graph.evidence_parts)),
    )
}

fn bind_one(origin: &mut Origin, part: &str) {
    match origin {
        Origin::Unbound if !part.trim().is_empty() => *origin = Origin::Known(part.to_owned()),
        Origin::Known(known) if known == part => {}
        _ => *origin = Origin::Unknown,
    }
}

fn bind(origins: &mut BTreeMap<String, Origin>, part: &str) {
    for origin in origins.values_mut() {
        bind_one(origin, part);
    }
}

fn bind_targets(
    targets: &mut BTreeMap<(String, String), Option<Target>>,
    source: &BTreeMap<String, Option<Target>>,
    imports: &BTreeMap<String, Origin>,
    part: &str,
) {
    for (id, target) in source {
        targets
            .entry((part.to_owned(), id.clone()))
            .or_insert_with(|| target.clone());
    }
    for (id, origin) in imports {
        let slot = targets.entry((part.to_owned(), id.clone())).or_insert(None);
        if matches!(origin, Origin::Unknown) {
            *slot = None;
        }
    }
}

fn known<'a>(origins: &'a BTreeMap<String, Origin>, id: &str) -> Option<&'a str> {
    match origins.get(id) {
        Some(Origin::Known(part)) => Some(part),
        _ => None,
    }
}

impl Graph {
    /// Retain the explicitly supplied system part of each module.
    pub fn with_part(mut self, part: &str) -> Self {
        if self.joined {
            return self;
        }
        bind(&mut self.import_parts, part);
        bind(&mut self.evidence_parts, part);
        bind_one(&mut self.part_binding, part);
        for import in &mut self.imports {
            import.origin_part = known(&self.import_parts, import.id()).map(str::to_owned);
        }
        if let Origin::Known(part) = &self.part_binding {
            bind_targets(
                &mut self.origin_targets,
                &self.source_targets,
                &self.import_parts,
                part,
            );
        } else {
            for target in self.origin_targets.values_mut() {
                *target = None;
            }
        }
        for (_, module) in self.modules.iter() {
            let stated = (!part.trim().is_empty()).then(|| part.to_owned());
            self.module_parts
                .entry(module.name().to_owned())
                .and_modify(|known| {
                    *known = known.take().filter(|value| Some(value) == stated.as_ref());
                })
                .or_insert(stated);
        }
        self
    }

    /// A single unbound scan has its own target index. Joined scans require a unique part.
    pub(super) fn observed_target(&self, import: &crate::imports::Import) -> Option<&Target> {
        match import.origin_part() {
            Some(part) => self.target_of_import(part, import.id()),
            None if !self.joined && matches!(self.part_binding, Origin::Unbound) => {
                self.source_targets.get(import.id())?.as_ref()
            }
            None => None,
        }
    }

    /// The unique collector target for one explicit part and import ID.
    pub fn target_of_import(&self, part: &str, import_id: &str) -> Option<&Target> {
        self.origin_targets
            .get(&(part.to_owned(), import_id.to_owned()))
            .and_then(Option::as_ref)
    }

    /// The explicit part of an unambiguous observed import.
    pub fn part_of_import(&self, import_id: &str) -> Option<&str> {
        known(&self.import_parts, import_id)
    }

    /// The explicit part of an unambiguous evidence identity.
    pub fn part_of_evidence(&self, evidence_id: &str) -> Option<&str> {
        known(&self.evidence_parts, evidence_id)
    }

    /// The recorded part of a module, when known and unambiguous.
    pub fn part_of_module(&self, module: &str) -> Option<&str> {
        self.module_parts.get(module).and_then(Option::as_deref)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/graph/part_tests.rs"]
mod tests;
