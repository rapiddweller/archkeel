// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Indexes the gap records that the explain rows cite.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::data::{DispatchCause, DispatchHold};
use archkeel_model::{CoverageGap, PairOrigin};

pub(super) fn whole_ids(gaps: &[CoverageGap]) -> Vec<String> {
    gaps.iter()
        .filter(|gap| gap.whole)
        .map(|gap| gap.id.clone())
        .collect()
}

type Pair = (String, String, Option<PairOrigin>);

pub(super) fn pair_ids(pairs: &[Pair], gaps: &[CoverageGap]) -> Vec<String> {
    let pairs: BTreeSet<(&str, &str)> = pairs
        .iter()
        .map(|(source, target, _)| (source.as_str(), target.as_str()))
        .collect();
    gaps.iter()
        .filter(|gap| match (&gap.source, &gap.module) {
            (Some(source), Some(module)) => pairs.contains(&(source.as_str(), module)),
            _ => false,
        })
        .map(|gap| gap.id.clone())
        .collect()
}

pub(super) struct Compiler<'a> {
    by_pair: BTreeMap<(&'a str, &'a str), &'a DispatchHold>,
    by_id: BTreeMap<&'a str, &'a DispatchHold>,
}

impl<'a> Compiler<'a> {
    pub(super) fn of(gaps: &'a [CoverageGap]) -> Self {
        let mut by_pair = BTreeMap::new();
        let mut by_id = BTreeMap::new();
        for gap in gaps {
            if let Some(hold) = gap.rust_dispatch.as_deref() {
                by_pair.insert((hold.source.as_str(), hold.target.as_str()), hold);
                by_id.insert(gap.id.as_str(), hold);
            }
        }
        Self { by_pair, by_id }
    }

    pub(super) fn pair(&self, source: &str, target: &str) -> Option<DispatchHold> {
        self.by_pair
            .get(&(source, target))
            .map(|hold| (*hold).clone())
    }

    pub(super) fn counts(
        &self,
        pairs: &[Pair],
        scoped: &[String],
    ) -> BTreeMap<DispatchCause, usize> {
        let mut counts = BTreeMap::new();
        let dispatches = pairs.iter().filter_map(|(source, target, _)| {
            self.by_pair.get(&(source.as_str(), target.as_str()))
        });
        let scoped = scoped.iter().filter_map(|id| self.by_id.get(id.as_str()));
        for hold in dispatches.chain(scoped) {
            *counts.entry(hold.cause).or_insert(0) += 1;
        }
        counts
    }
}
