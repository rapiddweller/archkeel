// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Platform coverage remains visible in system reports after a join.

use archkeel_facts::door::{PlatformGap, WrittenSites};

use crate::graph::{
    join::tests::{first, second},
    Graph,
};
use crate::settings::{Producer, Settings};

fn row(file: &str, line: i64, cfg: &str) -> PlatformGap {
    PlatformGap {
        file: file.into(),
        line,
        cfg: cfg.into(),
    }
}

fn part(trusted: bool, rows: Vec<PlatformGap>) -> Graph {
    let mut facts = crate::edges::tests::golden().expect("fixture").facts;
    facts.written_sites = Some(WrittenSites {
        platform_coverage: rows,
        ..WrittenSites::default()
    });
    let producer = if trusted {
        Producer::Trusted
    } else {
        Producer::External
    };
    Graph::recorded(&facts, Settings::default().with_producer(producer)).expect("graph")
}

fn coverage(graph: Graph) -> Vec<PlatformGap> {
    let contract =
        archkeel_contract::testing::architecture_fixture_contract(&[]).expect("contract");
    let model = crate::Model::of_directories(&contract, graph, None)
        .map_err(|error| error.1)
        .expect("model");
    model.platform_coverage().to_vec()
}

#[test]
fn platform_rows_survive_single_and_same_profile_joins() {
    let a = row("a.rs", 3, "windows");
    let b = row("b.rs", 9, "unix");
    let c = row("a.rs", 3, "target_os=other");
    let one = part(true, vec![b.clone(), a.clone(), c.clone()]);
    assert_eq!(
        coverage(part(true, vec![b.clone(), a.clone(), c.clone()])),
        vec![b.clone(), a.clone(), c.clone()]
    );
    let mut two = second();
    two.written_doors = part(true, vec![a.clone()]).written_doors;
    let joined = Graph::join(vec![one, two]).expect("join");
    assert!(joined.written_doors().is_none());
    assert_eq!(coverage(joined), vec![c, a.clone(), b.clone()]);
}

#[test]
fn mixed_profiles_keep_rows_but_reject_untrusted_receipts() {
    let a = row("a.rs", 3, "windows");
    let mut other = second();
    other.settings = Settings::new("other".into(), "another-profile".into(), vec![]);
    let untrusted = part(false, vec![row("fake.rs", 1, "windows")]);
    assert!(coverage(part(false, vec![row("fake.rs", 1, "windows")])).is_empty());
    other.written_doors = untrusted.written_doors;
    let mut first = first();
    first.written_doors = part(true, vec![a.clone()]).written_doors;
    let joined = Graph::join(vec![first, other]).expect("join");
    assert!(joined.is_mixed());
    assert!(joined.written_doors().is_none());
    assert_eq!(coverage(joined), vec![a]);
}

#[test]
fn mixed_profiles_keep_each_trusted_profile_and_ignore_unlinked_facts() {
    let a = row("a.rs", 3, "windows");
    let b = row("b.rs", 2, "unix");
    let mut left = first();
    left.written_doors = part(true, vec![a.clone()]).written_doors;
    let mut right = second();
    right.settings = Settings::new("other".into(), "another-profile".into(), vec![]);
    right.written_doors = part(true, vec![b.clone(), a.clone()]).written_doors;
    let mut same_profile = second();
    same_profile.settings = Settings::new("other".into(), "another-profile".into(), vec![]);
    same_profile.written_doors = part(true, vec![b.clone()]).written_doors;
    let profile = Graph::join(vec![right, same_profile]).expect("profile join");
    let joined = Graph::join(vec![profile, left]).expect("system join");
    assert_eq!(coverage(joined), vec![a, b]);

    let mut facts = crate::edges::tests::golden().expect("fixture").facts;
    facts.written_sites = Some(WrittenSites {
        platform_coverage: vec![row("fake.rs", 1, "windows")],
        ..WrittenSites::default()
    });
    let settings = Settings::default().with_producer(Producer::Trusted);
    let analysis = facts.analysis_capabilities();
    let unlinked = Graph::from_facts(
        &facts,
        analysis,
        settings,
        crate::TrojanHorses::default(),
        false,
    )
    .expect("graph");
    assert!(coverage(unlinked).is_empty());
}
