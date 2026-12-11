// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Explicit part provenance of the existing joined graph.

use std::collections::BTreeMap;

use super::Graph;

#[derive(Clone, Debug)]
pub(super) enum Origin {
    Unbound,
    Known(String),
    Unknown,
}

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

fn bind(origins: &mut BTreeMap<String, Origin>, part: &str) {
    for origin in origins.values_mut() {
        match origin {
            Origin::Unbound if !part.trim().is_empty() => *origin = Origin::Known(part.to_owned()),
            Origin::Known(known) if known == part => {}
            _ => *origin = Origin::Unknown,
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
mod tests {
    use super::*;
    use crate::graph::join::tests::{first, other_profile};
    use crate::graph_join::JoinRefusal;

    #[test]
    fn module_part_is_explicit_and_survives_the_existing_join() {
        let one = first();
        let name = one.modules.iter().next().unwrap().1.name().to_owned();
        assert_eq!(one.part_of_module(&name), None);
        let one = one.with_part("first");
        assert_eq!(one.part_of_module(&name), Some("first"));
        assert_eq!(
            first()
                .with_part("first")
                .with_part("other")
                .part_of_module(&name),
            None
        );
        let two = other_profile("python", "py.main").with_part("second");
        let joined = Graph::join(vec![one, two]).expect("parts join");
        assert_eq!(joined.part_of_module(&name), Some("first"));
        assert_eq!(joined.part_of_module("py.main"), Some("second"));
        assert_eq!(joined.part_of_module("absent"), None);
        let same_profile = Graph::join(vec![
            first().with_part("first"),
            other_profile("", "other.main").with_part("second"),
        ])
        .expect("same profile joins");
        assert_eq!(same_profile.part_of_module(&name), Some("first"));
        assert_eq!(same_profile.part_of_module("other.main"), Some("second"));
        let collision = Graph::join(vec![
            other_profile("python", "same").with_part("first"),
            other_profile("rust", "same").with_part("second"),
        ]);
        assert!(matches!(
            collision,
            Err(JoinRefusal::DuplicateModule { .. })
        ));
    }

    #[test]
    fn import_and_evidence_parts_are_separate_and_collisions_are_unknown() {
        let mut first_part = first();
        first_part.import_parts = identities(["same", "duplicate", "duplicate"].into_iter());
        first_part.evidence_parts = identities(["same", "other"].into_iter());
        assert_eq!(first_part.part_of_import("same"), None);
        assert_eq!(first_part.part_of_evidence("same"), None);
        let first_part = first_part.with_part("one");
        assert_eq!(first_part.part_of_import("same"), Some("one"));
        assert_eq!(first_part.part_of_import("duplicate"), None);
        assert_eq!(first_part.part_of_evidence("same"), Some("one"));
        assert_eq!(first_part.part_of_evidence("absent"), None);
        let mut second_part = other_profile("python", "py.other");
        second_part.import_parts = identities(["same", "evidence-only"].into_iter());
        second_part.evidence_parts = identities(["evidence-only"].into_iter());
        let joined = Graph::join(vec![first_part, second_part.with_part("two")]).expect("join");
        assert_eq!(joined.part_of_import("same"), None);
        assert_eq!(joined.part_of_evidence("same"), Some("one"));
        assert_eq!(joined.part_of_import("evidence-only"), Some("two"));
        assert_eq!(joined.part_of_evidence("evidence-only"), Some("two"));
        assert_eq!(joined.part_of_import("duplicate"), None);
        assert_eq!(joined.part_of_evidence("other"), Some("one"));
    }

    #[test]
    fn collector_graph_retains_real_import_and_evidence_identities() {
        let graph = first();
        let import = graph
            .imports()
            .iter()
            .find(|row| graph.import_parts.contains_key(row.id()))
            .expect("recorded import")
            .id()
            .to_owned();
        let evidence = graph
            .evidence_parts
            .keys()
            .next()
            .expect("recorded evidence")
            .clone();
        assert_eq!(graph.part_of_import(&import), None);
        assert_eq!(graph.part_of_evidence(&evidence), None);
        let graph = graph.with_part("one");
        assert_eq!(graph.part_of_import(&import), Some("one"));
        assert_eq!(graph.part_of_evidence(&evidence), Some("one"));
    }

    #[test]
    fn missing_conflicting_and_repeated_parts_stay_unknown() {
        let graph = first();
        let id = graph.import_parts.keys().next().expect("import").clone();
        assert_eq!(first().with_part("").part_of_import(&id), None);
        assert_eq!(
            first()
                .with_part("one")
                .with_part("two")
                .with_part("one")
                .part_of_import(&id),
            None
        );
        let mut other = other_profile("python", "py.other");
        other.import_parts = graph.import_parts.clone();
        let joined =
            Graph::join(vec![graph.with_part("one"), other.with_part("one")]).expect("join");
        assert_eq!(joined.part_of_import(&id), None);
    }
}
