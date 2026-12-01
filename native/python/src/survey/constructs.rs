// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Written constructs with lexical owners (AD-658, AD-666, AD-680, AD-682, AD-684, AD-686).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use archkeel_facts::{ImportFact, Record};

use super::binders::Binders;
use super::class_writes::ClassWrites;
use super::declared::placeholder as declarations;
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
    (modules, binders, imports): (&[Module], &[Binders], &[Record<ImportFact>]),
    sets: (&HashSet<String>, &HashSet<String>),
    (writes, closed_initialization, all_inputs_read): (&ClassWrites, bool, bool),
    stdlib: &HashSet<&str>,
    evidence: &mut EvidenceMap,
) -> Findings {
    let protocol_if_declared =
        all_inputs_read && declarations::standard_protocol(modules, imports, stdlib, writes);
    let protocol_unchanged = closed_initialization && protocol_if_declared;
    let mut records = Vec::new();
    let mut signals = Vec::new();
    let mut support = Support::start();
    let typing_shadowed = writes.shadows("typing") || writes.shadows("typing_extensions");
    let by_module = declarations::by_module(imports);
    let mut own: BTreeMap<String, BTreeMap<String, BTreeSet<Construct>>> = BTreeMap::new();
    for (module, binders) in modules.iter().zip(binders) {
        let source_imports = by_module
            .get(module.name.as_str())
            .map_or(&[][..], Vec::as_slice);
        let decisions =
            declarations::decisions(module, binders, source_imports, sets, protocol_unchanged);
        let mut found = nodes::one(module, binders, typing_shadowed, evidence);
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
        protocol_if_declared,
        exports: BTreeMap::new(),
    }
}
