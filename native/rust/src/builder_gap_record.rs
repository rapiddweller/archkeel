// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Writes the fact records of compact gaps.

use archkeel_facts::data::{DispatchHold, DispatchSite, GapData};
use archkeel_facts::ids::ModuleName;
use archkeel_facts::vocab::ResolutionDimension;
use archkeel_facts::{GapFact, Record};

use super::Builder;
use crate::site::Site;

impl Builder {
    pub(crate) fn mark_implementation_evidence(&mut self, slot: u32) {
        if let Some(gap) = usize::try_from(slot)
            .ok()
            .and_then(|i| self.pair_gaps.get_mut(i))
        {
            gap.implementation_evidence = true;
        }
    }

    /// Keep a written location for each open call without adding a second pair gap.
    pub(crate) fn record_pair_call(
        &mut self,
        (source, target): (&str, &str),
        (rel, site): (&str, &Site),
        reason: &str,
    ) {
        let Some(&slot) = self
            .find_text(source)
            .zip(self.find_text(target))
            .and_then(|pair| self.gapped.get(&pair))
        else {
            return;
        };
        let Ok(index) = usize::try_from(slot) else {
            return;
        };
        if self
            .pair_gaps
            .get(index)
            .is_none_or(|gap| gap.runtime_effects)
        {
            return;
        }
        let evidence = self.cite(rel, site);
        let evidence = self.strings.intern(&evidence);
        let Some(gap) = self.pair_gaps.get_mut(index) else {
            return;
        };
        if gap.implementation_evidence {
            let reason = self.strings.intern(reason);
            self.pair_gap_index
                .remove(&(gap.reason, gap.evidence, gap.source));
            self.pair_gap_index
                .insert((reason, evidence, gap.source), slot);
            gap.reason = reason;
            gap.evidence = evidence;
            gap.implementation_evidence = false;
            if let Some(hold) = &mut gap.rust_dispatch {
                hold.caller = Some(DispatchSite {
                    file: rel.to_owned(),
                    line: Some(site.line),
                });
            }
        } else if evidence != gap.evidence {
            gap.other_calls.insert(evidence);
        }
    }
}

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
