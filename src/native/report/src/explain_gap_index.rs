// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Indexes the gap records that the explain rows cite.

use std::collections::BTreeSet;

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
