// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn cycle_candidates_follow_a_deep_chain_without_recursion() {
    let last = 99_999;
    let mut chain: BTreeSet<_> = (0..last).map(|node| (node, node + 1)).collect();
    assert!(cycles(&chain, Some).is_empty());
    chain.insert((last, 0));
    assert_eq!(
        shared_cycle(&cycles(&chain, Some), last, 0).unwrap().len(),
        last + 1
    );
}

#[test]
fn joined_profile_recomputes_pair_gap_module_cycle_across_parts() {
    let mut part_a = crate::graph::join::tests::first();
    let mut part_b = crate::graph::join::tests::second();
    let template = part_a.imports()[0].clone();
    part_a.imports.clear();
    let (a_mod, b_mod) = {
        let mut names = part_a.module_rows().map(|(_, m)| m.name().to_owned());
        (names.next().unwrap(), names.next().unwrap())
    };
    part_a
        .observed
        .pair_gaps
        .push(crate::observed::ObservedPairGap {
            id: "GAP-AB".to_owned(),
            source: a_mod.clone(),
            target: b_mod.clone(),
            dispatch: false,
            execution: false,
            no_name_route: false,
            module_cycle: None,
        });
    part_b.imports.push(Import {
        source_module: b_mod.clone(),
        target_module: a_mod.clone(),
        resolved: crate::imports::Resolved::Local,
        ..template
    });
    let joined = crate::Graph::join(vec![part_a, part_b]).expect("same profile joins");
    let gap = joined
        .observed()
        .pair_gaps
        .iter()
        .find(|g| g.id == "GAP-AB")
        .expect("pair gap kept");
    let cycle = gap
        .module_cycle
        .as_ref()
        .expect("module cycle recomputed across joined parts");
    assert!(cycle.contains(&a_mod) && cycle.contains(&b_mod));
}
