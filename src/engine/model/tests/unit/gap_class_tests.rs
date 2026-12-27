// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The class of a gap and the stable key of the cause (AD-564).

use std::collections::HashSet;

use archkeel_facts::data::{GapData, GapEffect};
use archkeel_facts::ids::{FactId, ModuleName};
use archkeel_facts::vocab::ResolutionDimension;
use archkeel_facts::{GapFact, Record};

use super::{class, effect_of, nature, Class, Doubt, Nature, Scoped};
use crate::causes::Cause;
use crate::reason::Reason;
use crate::reason_key::stable;

fn names(names: &[&str]) -> Vec<ModuleName> {
    names.iter().map(|name| ModuleName::new(*name)).collect()
}

fn gap(source: Option<&str>, effect: Option<GapEffect>) -> GapData {
    let mut data = GapData::at("site", "shop.a");
    data.source_module = source.map(ModuleName::new);
    data.effect = effect;
    data
}

#[test]
fn each_doubt_of_a_gap_goes_to_the_wider_class() {
    let known = HashSet::from(["shop.a", "shop.b"]);
    let edges = |sources: &[&str]| {
        Some(GapEffect::Edges {
            sources: names(sources),
        })
    };
    let modules = |modules: &[&str]| {
        Some(GapEffect::Modules {
            modules: names(modules),
        })
    };
    let layout = |modules: &[&str]| {
        Some(GapEffect::Layout {
            modules: names(modules),
        })
    };
    let rows = [
        (gap(None, None), Class::Whole),
        (gap(Some("shop.b"), None), Class::Pair),
        // The two names of a pair form are one module: it is no pair (`coverage::droppable`).
        (gap(Some("shop.a"), None), Class::Whole),
        (gap(None, edges(&["shop.a"])), Class::Effect),
        (gap(None, modules(&["shop.a", "shop.b"])), Class::Effect),
        (gap(None, Some(GapEffect::EveryModule)), Class::Effect),
        (gap(None, Some(GapEffect::GlobalRead)), Class::Whole),
        (gap(None, edges(&[])), Class::Whole),
        (gap(None, modules(&[])), Class::Whole),
        (gap(None, edges(&["shop.a", "shop.c"])), Class::Whole),
        (gap(None, modules(&["shop.c"])), Class::Whole),
        (gap(None, layout(&["shop.a"])), Class::Effect),
        (gap(None, layout(&[])), Class::Whole),
        (gap(None, layout(&["shop.c"])), Class::Whole),
        (gap(Some("shop.b"), layout(&["shop.a"])), Class::Whole),
        (gap(Some("shop.b"), edges(&["shop.a"])), Class::Whole),
        (
            gap(Some("shop.b"), Some(GapEffect::EveryModule)),
            Class::Whole,
        ),
    ];
    for (data, expected) in rows {
        let collection = GapFact::CollectionGap(data.clone());
        assert_eq!(class(&collection, &known), expected, "{data:?}");
    }
}

#[test]
fn a_resolution_gap_without_an_effect_leaves_the_code_unknown_and_not_the_layout() {
    let known = HashSet::from(["shop.a", "shop.b"]);
    let resolution = |data: GapData| GapFact::SourceResolutionGap(data);
    // No effect, no pair: the code of every module, so `L` stays known (a collection gap of the
    // same shape keeps the whole scope unknown).
    assert_eq!(class(&resolution(gap(None, None)), &known), Class::Effect);
    assert_eq!(
        class(&GapFact::CollectionGap(gap(None, None)), &known),
        Class::Whole
    );
    assert_eq!(
        effect_of(&resolution(gap(None, None))),
        Some(GapEffect::EveryModule)
    );
    assert_eq!(effect_of(&GapFact::CollectionGap(gap(None, None))), None);
    // A pair form stays a pair gap (AD-357), and a stated effect stays the stated effect.
    assert_eq!(
        class(&resolution(gap(Some("shop.b"), None)), &known),
        Class::Pair
    );
    assert_eq!(effect_of(&resolution(gap(Some("shop.b"), None))), None);
    let layout = Some(GapEffect::Layout {
        modules: names(&["shop.a"]),
    });
    assert_eq!(effect_of(&resolution(gap(None, layout.clone()))), layout);
}

#[test]
fn a_global_read_needs_an_observed_module_and_cannot_cover_a_hazard() {
    use archkeel_facts::data::{OperationAnchor, RuntimeSite, RuntimeSiteKind};

    let mut data = gap(None, Some(GapEffect::GlobalRead));
    data.resolution_dimension = Some(ResolutionDimension::Imports);
    let known = HashSet::from(["shop.a"]);
    let fact = GapFact::SourceResolutionGap(data.clone());
    assert_eq!(class(&fact, &known), Class::Effect);
    assert_eq!(class(&fact, &HashSet::new()), Class::Whole);
    data.runtime_hazard = true;
    assert_eq!(
        class(&GapFact::SourceResolutionGap(data.clone()), &known),
        Class::Whole
    );
    let anchor = OperationAnchor::of("size", "window.innerWidth").unwrap();
    data.runtime_site = RuntimeSite::exact("a", "size", anchor, "window.innerWidth");
    data.runtime_site_kind = Some(RuntimeSiteKind::DynamicImport);
    let classify = |data: &GapData| class(&GapFact::SourceResolutionGap(data.clone()), &known);
    assert_eq!(classify(&data), Class::Whole);
    data.runtime_site_kind = Some(RuntimeSiteKind::TypescriptRuntime);
    assert_eq!(classify(&data), Class::Whole);
    data.no_name_route = true;
    assert_eq!(classify(&data), Class::Effect);
    data.runtime_site = None;
    assert_eq!(classify(&data), Class::Whole);
}

#[test]
fn a_label_cannot_prove_dispatch_or_replace_the_site() {
    use archkeel_facts::data::{OperationAnchor, RuntimeSite, RuntimeSiteKind};

    let known = HashSet::from(["shop.a"]);
    let mut data = gap(
        None,
        Some(GapEffect::Edges {
            sources: names(&["shop.a"]),
        }),
    );
    data.runtime_hazard = true;
    data.runtime_site_kind = Some(RuntimeSiteKind::RustDispatch);
    let anchor = OperationAnchor::of("apply", "f()").unwrap();
    data.runtime_site = RuntimeSite::exact("a", "apply", anchor, "f()");
    let classify = |data: &GapData| {
        let fact = GapFact::CollectionGap(data.clone());
        let class = class(&fact, &known);
        let record = Record::unknown(FactId::new("G"), "call", Some("E1"), "shop.a", fact);
        nature(&record, class, &known)
    };
    assert_eq!(classify(&data), Nature::MissingInput);
    data.dispatch = true;
    data.runtime_site_kind = Some(RuntimeSiteKind::TypescriptRuntime);
    assert_eq!(classify(&data), Nature::Window);
    data.runtime_site = None;
    assert_eq!(classify(&data), Nature::MissingInput);
}

#[test]
fn only_a_cited_runtime_effect_with_observed_endpoints_is_a_window() {
    let observed = HashSet::from(["shop.a", "shop.b"]);
    let mut written = gap(None, Some(GapEffect::EveryModule));
    let unresolved = GapFact::SourceResolutionGap(written.clone());
    written.runtime_hazard = true;
    let runtime = GapFact::SourceResolutionGap(written);
    let mut dispatch = gap(Some("shop.b"), None);
    dispatch.dispatch = true;
    dispatch.resolution_dimension = Some(ResolutionDimension::RuntimeEffects);
    let internal = GapFact::CollectionGap(dispatch.clone());
    let mut missing_target = dispatch.clone();
    missing_target.module = Some(ModuleName::new("shop.unobserved"));
    dispatch.source_module = Some(ModuleName::new("shop.unobserved"));
    let unobserved = GapFact::CollectionGap(dispatch);
    for (fact, site, expected) in [
        (unresolved, Some("E1"), Nature::MissingInput),
        (runtime.clone(), Some("E1"), Nature::Window),
        (runtime, None, Nature::MissingInput),
        (internal, Some("E1"), Nature::Window),
        (unobserved, Some("E1"), Nature::MissingInput),
        (
            GapFact::CollectionGap(missing_target),
            Some("E1"),
            Nature::MissingInput,
        ),
    ] {
        let class = class(&fact, &observed);
        let record = Record::unknown(FactId::new("G"), "ambiguous text", site, "shop.a", fact);
        assert_eq!(nature(&record, class, &observed), expected);
    }
}

fn scoped(ids: &[&str], doubts: Vec<Doubt>) -> Scoped {
    Scoped {
        ids: ids.iter().map(|id| (*id).to_owned()).collect(),
        doubts,
    }
}

#[test]
fn the_cause_names_the_doubts_and_its_key_holds_no_gap_id() {
    let doubts = vec![
        Doubt::Edges("shop.a".to_owned()),
        Doubt::Code("shop.b".to_owned()),
        Doubt::EveryModule,
    ];
    let first = Reason::NotComplete(Cause::ScopedGaps(scoped(&["U-1", "U-2"], doubts.clone())));
    assert_eq!(
        first.to_string(),
        "incomplete scope: 2 gaps leave unknown what the rule reads: the import edges \
         of shop.a, the code of shop.b, the code of every module"
    );
    let key = stable(&first);
    let words: Vec<(&str, &str)> = key
        .iter()
        .map(|entry| (entry.kind.as_str(), entry.reason.as_str()))
        .collect();
    assert_eq!(
        words,
        [
            ("gap_effect", "edges: shop.a"),
            ("gap_effect", "modules: shop.b"),
            ("gap_effect", "every_module"),
        ]
    );
    // The same doubts of other gaps are the same key; another doubt is another key.
    let moved = Reason::NotComplete(Cause::ScopedGaps(scoped(&["U-9"], doubts)));
    assert_eq!(stable(&moved), key);
    let other = vec![Doubt::Edges("shop.c".to_owned())];
    let other = Reason::NotComplete(Cause::ScopedGaps(scoped(&["U-1", "U-2"], other)));
    assert_ne!(stable(&other), key);
}
