// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: an unresolved import that a gap with an effect names (AD-564). The gap names it only
// when its effect leaves the code of the source unknown: else the import keeps the whole scope
// unknown, because a re-export through it can be a route that no effect covers.

use std::iter::empty;

use archkeel_facts::data::{GapData, GapEffect, ImportData};
use archkeel_facts::envelope::Profile;
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};
use archkeel_facts::vocab::ResolutionDimension;
use archkeel_facts::{GapFact, ImportFact, Record};

use super::{split, Published};
use crate::edges::tests::unresolved;

/// A gap of the imports at `module` that cites `evidence`, with `effect`.
fn gap(module: &str, evidence: Vec<EvidenceId>, effect: Option<GapEffect>) -> Record<GapFact> {
    let mut fact = GapFact::resolution("site", module);
    if let GapFact::SourceResolutionGap(data) = &mut fact {
        data.effect = effect;
    }
    let mut record = Record::unknown(FactId::new("UNKNOWN-E"), "site", None, module, fact);
    record.evidence_ids = evidence;
    record
}

/// A collection gap of the imports at `module` that cites `evidence` and states no effect.
fn collection_gap(module: &str, evidence: Vec<EvidenceId>) -> Record<GapFact> {
    let mut data = GapData::at("site", module);
    data.resolution_dimension = Some(ResolutionDimension::Imports);
    let fact = GapFact::CollectionGap(data);
    let mut record = Record::unknown(FactId::new("UNKNOWN-C"), "site", None, module, fact);
    record.evidence_ids = evidence;
    record
}

#[test]
fn only_the_declared_gap_stops_covering_an_unresolved_import() {
    let (mut reply, _, module, evidence) = unresolved().expect("the golden reply");
    let site = gap(&module, evidence, None);
    let id = site.fact_id().clone();
    reply.facts.coverage.gaps = vec![site];
    let marks = reply.facts.profile.target_marks();
    let other = split(&reply.facts, marks, ["UNKNOWN-other"].into_iter());
    assert_eq!(other.covered[id.as_str()].len(), 1);
    assert!(other.unknown.is_empty());
    let applied = split(&reply.facts, marks, [id.as_str()].into_iter());
    assert!(applied.covered.is_empty());
    assert_eq!(applied.unknown.len(), 1);
}

#[test]
fn a_resolution_gap_without_an_effect_leaves_the_code_unknown_and_names_a_cited_import() {
    let (mut reply, _, module, evidence) = unresolved().expect("the golden reply");
    let mut cited = evidence.clone();
    cited.push(EvidenceId::new("EVD-more"));
    // A resolution gap states no effect: the code of every module is unknown, so it names each
    // import that it cites. A collection gap of the same shape names only the same site.
    for (site, unknown) in [
        (gap("other.module", cited.clone(), None), 0),
        (gap(&module, evidence.clone(), None), 0),
        (gap(&module, vec![EvidenceId::new("EVD-other")], None), 1),
        (collection_gap("other.module", cited), 1),
        (collection_gap(&module, evidence), 0),
    ] {
        reply.facts.coverage.gaps = vec![site.clone()];
        assert_eq!(
            split(&reply.facts, reply.facts.profile.target_marks(), empty())
                .unknown
                .len(),
            unknown,
            "{:?}",
            site.payload()
        );
    }
}

#[test]
fn a_gap_with_an_effect_names_an_unresolved_import_only_when_the_effect_covers_its_code() {
    let (mut reply, _, module, evidence) = unresolved().expect("the golden reply");
    let modules = |name: &str| GapEffect::Modules {
        modules: vec![ModuleName::new(name)],
    };
    let edges = GapEffect::Edges {
        sources: vec![ModuleName::new(&module)],
    };
    let layout = GapEffect::Layout {
        modules: vec![ModuleName::new(&module)],
    };
    // A gap elsewhere that cites the import among other uses: its module is not the source.
    let mut cited = evidence.clone();
    cited.push(EvidenceId::new("EVD-more"));
    for (site, unknown) in [
        (gap(&module, evidence.clone(), Some(modules(&module))), 0),
        (
            gap("other.module", cited.clone(), Some(GapEffect::EveryModule)),
            0,
        ),
        (
            gap("other.module", cited.clone(), Some(modules(&module))),
            0,
        ),
        (gap(&module, evidence.clone(), Some(edges)), 1),
        (gap(&module, evidence.clone(), Some(layout)), 1),
        (
            gap(&module, evidence.clone(), Some(modules("other.module"))),
            1,
        ),
        (gap("other.module", cited, None), 0),
        (
            gap(
                &module,
                vec![EvidenceId::new("EVD-other")],
                Some(GapEffect::EveryModule),
            ),
            1,
        ),
    ] {
        reply.facts.coverage.gaps = vec![site.clone()];
        assert_eq!(
            split(&reply.facts, reply.facts.profile.target_marks(), empty())
                .unknown
                .len(),
            unknown,
            "{:?}",
            site.payload()
        );
    }
}

#[test]
fn old_route_flags_do_not_prove_the_end_of_a_rust_item_route() {
    let mut data = ImportData::statement();
    data.symbol = Some("alias".to_owned());
    data.reexport_chain = Some(vec!["base.alias".to_owned()]);
    let wire = serde_json::to_value(&data).expect("an old reply without the flag");
    assert!(wire.get("route_complete").is_none());
    let mut old = ImportFact::Import(serde_json::from_value(wire).expect("read the old reply"));
    let (mut reply, ..) = unresolved().expect("the golden reply");
    reply.facts.profile = Profile::Rust;
    let rust = reply.facts.analysis_capabilities();
    reply.facts.profile = Profile::Dart;
    let dart = reply.facts.analysis_capabilities();
    let complete = |fact: &ImportFact, analysis| Published::of(fact, analysis).complete;
    assert!(!complete(&old, rust));
    assert!(complete(&old, dart));
    old.data_mut().route_complete = Some(false);
    assert!(!complete(&old, dart));
    old.data_mut().route_complete = Some(true);
    assert!(complete(&old, rust));
    old.data_mut().reexport_chain = None;
    assert!(!complete(&old, rust));
    old.data_mut().symbol = None;
    old.data_mut().route_complete = None;
    assert!(complete(&old, rust));
}
