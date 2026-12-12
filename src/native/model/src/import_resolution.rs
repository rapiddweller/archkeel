// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Matches unresolved imports with the gaps that cover them.

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::GapEffect;
use archkeel_facts::envelope::{Facts, Target};
use archkeel_facts::vocab::ResolutionDimension;
use archkeel_facts::{ImportFact, Record, Section};

/// A gap of the import resolution: its id, the module and the evidence that it names, and its
/// effect.
pub(super) struct Site<'f> {
    pub(super) id: &'f str,
    pub(super) module: Option<&'f str>,
    pub(super) evidence: Vec<&'f str>,
    pub(super) effect: Option<GapEffect>,
}

impl Site<'_> {
    /// True when the gap names the unresolved import of `source` at `cited` and its effect leaves
    /// the code of `source` unknown (AD-564): the same site, or a citation of each evidence of
    /// the import. An unresolved import can bind or re-export a name, so an effect on the edges
    /// alone does not cover it. A gap without an effect (a collection gap) names an import only
    /// by the same site (`named` in `split`); a resolution gap states `every_module` (AD-1560).
    pub(super) fn covers(&self, source: &str, cited: &[&str]) -> bool {
        let Some(effect) = &self.effect else {
            return false;
        };
        let names = (self.module == Some(source) && self.evidence == cited)
            || (!cited.is_empty() && cited.iter().all(|id| self.evidence.contains(id)));
        let code = match effect {
            GapEffect::EveryModule => true,
            GapEffect::Modules { modules } => {
                modules.iter().any(|module| module.as_str() == source)
            }
            GapEffect::GlobalRead
            | GapEffect::Edges { .. }
            | GapEffect::Symbols { .. }
            | GapEffect::Layout { .. } => false,
        };
        names && code
    }
}

/// The gaps of the import resolution, in the order of the reply.
pub(super) fn resolution_sites(facts: &Facts) -> Vec<Site<'_>> {
    facts
        .coverage
        .gaps
        .iter()
        .filter_map(|gap| {
            let data = crate::coverage::data_of(&gap.data);
            (data.resolution_dimension == Some(ResolutionDimension::Imports)).then(|| Site {
                id: gap.id.as_str(),
                module: data.module.as_ref().map(|m| m.as_str()),
                evidence: evidence(gap),
                effect: crate::gap_class::effect_of(&gap.data),
            })
        })
        .collect()
}

pub(super) fn record_unresolved(
    found: &mut super::Split,
    record: &Record<ImportFact>,
    sites: &[Site<'_>],
    named: &HashSet<(Option<&str>, Vec<&str>)>,
) {
    let data = record.data.data();
    let source = data.source_module.as_str();
    let site = (Some(source), evidence(record));
    let covered = sites.iter().find(|gap| gap.covers(source, &site.1));
    let imports = match covered {
        Some(gap) => found.covered.entry(gap.id.to_owned()).or_default(),
        None if named.contains(&site) => return,
        None => &mut found.unknown,
    };
    imports.push(super::UnresolvedImport {
        id: record.id.as_str().to_owned(),
        source: source.to_owned(),
        target: data.target_module.as_str().to_owned(),
        evidence: site.1.into_iter().map(str::to_owned).collect(),
    });
}

/// The number of unresolved imports that each gap covers (AD-664): a declared reach cannot
/// narrow such a gap, because it does not resolve the imports.
pub(crate) fn covered(facts: &Facts) -> HashMap<&str, usize> {
    let targets: HashSet<&str> = facts
        .imports
        .iter()
        .filter(|target| matches!(target, Target::Unresolved { .. }))
        .map(|target| target.import_id().as_str())
        .collect();
    let sites = resolution_sites(facts);
    let mut found = HashMap::new();
    for record in facts.sections.iter().flat_map(records) {
        if !targets.contains(record.id.as_str()) {
            continue;
        }
        let source = record.data.data().source_module.as_str();
        let cited = evidence(record);
        for site in sites.iter().filter(|site| site.covers(source, &cited)) {
            *found.entry(site.id).or_default() += 1;
        }
    }
    found
}

pub(super) fn records(section: &Section) -> &[Record<ImportFact>] {
    match section {
        Section::Imports(records) => records,
        _ => &[],
    }
}

pub(super) fn evidence<D>(record: &Record<D>) -> Vec<&str> {
    record.evidence_ids.iter().map(|id| id.as_str()).collect()
}
