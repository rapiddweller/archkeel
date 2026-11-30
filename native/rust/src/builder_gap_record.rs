// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Writes the fact records of compact gaps.

use archkeel_facts::data::{DispatchHold, GapData};
use archkeel_facts::ids::ModuleName;
use archkeel_facts::vocab::ResolutionDimension;
use archkeel_facts::{GapFact, Record};

pub(super) fn compact_gap_record(
    strings: &[String],
    (source, target, reason, evidence): (u32, u32, u32, u32),
    (dispatch, resolution_dimension, no_name_route, source_resolution): (
        bool,
        Option<ResolutionDimension>,
        bool,
        bool,
    ),
    rust_dispatch: Option<Box<DispatchHold>>,
) -> Record<GapFact> {
    let source = pool_str(strings, source);
    let target = pool_str(strings, target);
    let reason = pool_str(strings, reason);
    let evidence = pool_str(strings, evidence);
    let mut data = GapData::at(reason, target);
    data.source_module = Some(ModuleName::new(source));
    data.dispatch = dispatch;
    data.no_name_route = no_name_route;
    data.resolution_dimension = resolution_dimension;
    data.rust_dispatch = rust_dispatch;
    let fact = if source_resolution {
        GapFact::SourceResolutionGap(data)
    } else {
        GapFact::CollectionGap(data)
    };
    Record::unknown_gap(reason, Some(evidence), source, fact).1
}

pub(super) fn pool_str(strings: &[String], id: u32) -> &str {
    usize::try_from(id)
        .ok()
        .and_then(|s| strings.get(s))
        .map_or("", String::as_str)
}
