// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The reading of each rule kind and the gaps that hold it (slice S7, AD-384 point 4).

use super::{intersects, PairGap, Reads};
use crate::selection::{dependency_sides, Selection};

fn known_owner() -> archkeel_model::ComponentId {
    static OWNER: std::sync::OnceLock<archkeel_model::ComponentId> = std::sync::OnceLock::new();
    *OWNER.get_or_init(|| {
        let contract = crate::tests::contract(|_| {}).unwrap();
        let reply = crate::tests::reply(|_| {}).unwrap();
        let model = archkeel_model::Model::derive(&contract, &reply, crate::tests::shop_settings())
            .unwrap();
        model.component("shop").unwrap()
    })
}

fn kept(source: &str, target: &str, observed: bool, owned: [bool; 2], external: bool) -> PairGap {
    PairGap {
        id: String::new(),
        source: source.to_owned(),
        target: target.to_owned(),
        observed,
        owners: owned.map(|known| known.then(known_owner)),
        target_external: external,
        dispatch: false,
        execution: false,
        no_name_route: false,
        module_cycle: None,
        component_cycle: None,
    }
}

const OWNED: [bool; 2] = [true, true];

#[test]
fn an_unobserved_end_holds_edge_readers_only() {
    let gap = kept("a.x", "b.y", false, OWNED, false);
    // AD-2260: the rule must read the evidence that the gap can change.
    assert!(!intersects(&gap, &Reads::NoEdge));
    assert!(!intersects(&gap, &Reads::Modules("b")));
    for reads in [
        Reads::ExternalImports(None),
        Reads::Members(vec!["z"]),
        Reads::Interface,
        Reads::Every,
    ] {
        assert!(intersects(&gap, &reads), "{reads:?}");
    }
}

#[test]
fn a_reading_without_edges_is_never_held_by_a_proven_pair() {
    let gap = kept("a.x", "b.y", true, [false, false], true);
    assert!(!intersects(&gap, &Reads::NoEdge));
    assert!(!intersects(&gap, &Reads::Modules("b")));
    assert!(intersects(&gap, &Reads::Every));
}

#[test]
fn an_external_reading_is_held_only_by_a_gap_into_a_module_with_an_external_import() {
    let read = Reads::ExternalImports(None);
    assert!(intersects(&kept("a.x", "b.y", true, OWNED, true), &read));
    assert!(!intersects(&kept("a.x", "b.y", true, OWNED, false), &read));
}

#[test]
fn a_member_reading_is_held_by_a_gap_that_touches_a_member_at_either_end() {
    let members = Reads::Members(vec!["app.m"]);
    for (from, to, expected) in [
        ("app.m.x", "app.n", true),
        ("app.n", "app.m", true),
        ("app.n", "app.o", false),
        ("app.mm", "app.o", false),
    ] {
        assert_eq!(
            intersects(&kept(from, to, true, OWNED, false), &members),
            expected
        );
    }
}

#[test]
fn a_side_reading_is_held_when_each_end_matches_its_side_or_has_no_one_owner() -> Result<(), String>
{
    let contract = dependency("app.domain", "app.data").ok_or("dependency contract")?;
    let reads = Reads::Sides(selected(&contract).ok_or("one dependency rule")?);
    for (from, to, owned, expected) in [
        ("app.domain.a", "app.data.b", OWNED, true),
        ("app.domain.a", "app.ui.b", OWNED, false),
        ("app.ui.a", "app.data.b", OWNED, false),
        ("app.data.b", "app.domain.a", OWNED, false),
        ("app.domain.a", "app.ui.b", [true, false], true),
        ("app.ui.a", "app.data.b", [false, true], true),
    ] {
        assert_eq!(
            intersects(&kept(from, to, true, owned, false), &reads),
            expected
        );
    }
    Ok(())
}

fn dependency(source: &str, target: &str) -> Option<archkeel_contract::Contract> {
    crate::tests::contract(|contract| {
        contract[0].1["rules"] = serde_json::json!([{
            "id": "DEP", "kind": "forbidden_dependency", "source": source, "target": target,
            "include_type_checking": true,
            "rationale": "Keep the sides apart.", "provenance": ["test"], "decided_by": "architect",
        }]);
    })
}

fn selected(contract: &archkeel_contract::Contract) -> Option<[Selection<'_>; 2]> {
    let [archkeel_contract::Rule::ForbiddenDependency(rule)] = contract.rules().as_slice() else {
        return None;
    };
    Some(dependency_sides(rule, &[]))
}

#[test]
fn an_internal_dispatch_can_only_hold_an_external_rule_that_names_its_target() {
    let mut dispatch = kept("a.x", "b.y", true, OWNED, true);
    dispatch.dispatch = true;
    assert!(!intersects(&dispatch, &Reads::ExternalImports(None)));
    assert!(!intersects(&dispatch, &Reads::ExternalImports(Some("pkg"))));
    assert!(intersects(&dispatch, &Reads::ExternalImports(Some("b"))));
    assert!(intersects(&dispatch, &Reads::Every));

    let lexical = kept("a.x", "b.y", true, OWNED, true);
    assert!(intersects(&lexical, &Reads::ExternalImports(Some("pkg"))));
    dispatch.observed = false;
    assert!(intersects(&dispatch, &Reads::ExternalImports(None)));
}

#[test]
fn only_a_witnessed_execution_pair_leaves_the_named_interface_known() {
    let mut gap = kept("a.x", "b.y", true, OWNED, false);
    gap.dispatch = true;
    assert!(intersects(&gap, &Reads::Interface));

    gap.execution = true;
    assert!(!intersects(&gap, &Reads::Interface));
    assert!(intersects(&gap, &Reads::Every));

    gap.owners[1] = None;
    assert!(intersects(&gap, &Reads::Interface));
}

#[test]
fn source_names_keep_unread_routes_but_not_proven_execution() -> Result<(), String> {
    let contract = dependency("a", "b").ok_or("dependency contract")?;
    let selected = selected(&contract).ok_or("one dependency rule")?;
    let reading = Reads::SourceNames(selected.clone());
    let mut gap = kept("a.x", "b.y", true, OWNED, false);
    gap.dispatch = true;
    assert!(intersects(&gap, &reading));

    gap.no_name_route = true;
    assert!(!intersects(&gap, &reading));
    assert!(intersects(&gap, &Reads::Sides(selected)));
    assert!(intersects(&gap, &Reads::Every));

    gap.owners[1] = None;
    assert!(intersects(&gap, &reading));
    gap.observed = false;
    assert!(intersects(&gap, &reading));
    Ok(())
}
