// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Written constructs with lexical owners (AD-658, AD-666, AD-680, AD-682, AD-684, AD-686).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use archkeel_facts::{ImportFact, Record};

use super::binders::Binders;
use super::bound::Bound;
use super::declared::{placeholder as declarations, shapes};
use super::support::{Construct, Support};
use crate::module::{EvidenceMap, Module};

#[path = "constructs_aliases.rs"]
mod aliases;
#[path = "constructs_annotation.rs"]
mod annotation;
#[path = "constructs_ignores.rs"]
mod ignores;
#[path = "constructs_imports.rs"]
mod imports;
#[path = "constructs_nodes.rs"]
mod nodes;
#[path = "constructs_placeholder.rs"]
mod placeholder;
#[path = "constructs_records.rs"]
mod records;
#[path = "constructs_walk.rs"]
mod walk;

use imports::through_imports;
use records::Findings;

pub(super) fn collect(
    (modules, binders, bounds): (&[Module], &[Binders], &[Bound]),
    (context, proof): (
        &super::declared::Context<'_>,
        &super::declared::standard::Proof,
    ),
    imports: &[Record<ImportFact>],
    sets: (&HashSet<String>, &HashSet<String>),
    all_inputs_read: bool,
    shadows: &super::hazards_split::RootShadows,
    evidence: &mut EvidenceMap,
) -> Findings {
    let mut records = Vec::new();
    let mut signals = Vec::new();
    let mut support = Support::start();
    let by_module = shapes::imports_by_module(imports);
    let mut own: BTreeMap<String, BTreeMap<String, BTreeSet<Construct>>> = BTreeMap::new();
    for ((module, binders), bound) in modules.iter().zip(binders).zip(bounds) {
        let names = shapes::module_names(module, binders, bound, &by_module, sets);
        let decisions = declarations::decisions(module, binders, &names);
        let types = annotation::Types {
            names,
            context,
            proof,
            postponed: super::class_writes::future_annotations(&module.tree),
            shadows,
            checked: HashSet::new(),
        };
        let mut found = nodes::one(module, binders, types, evidence);
        let (placeholders, coverage) = placeholder::collect(module, evidence, &decisions);
        found.records.extend(placeholders);
        found.support.observe_placeholder(coverage);
        records.extend(found.records);
        signals.extend(found.signals);
        own.insert(module.name.clone(), found.exports);
        support.meet(&found.support);
    }
    records.extend(through_imports(own, imports));
    support.settle();
    if !all_inputs_read {
        support.downgrade(Construct::Placeholder);
    }
    Findings {
        records,
        signals,
        support,
        exports: BTreeMap::new(),
    }
}
