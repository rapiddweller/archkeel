// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::Rule;

use super::*;

fn row<'a>(file: &'a str, owner: Option<&'a str>) -> Placed<'a> {
    Placed {
        file,
        name: file,
        owner,
    }
}

fn lines(paths: &[&str]) -> BTreeMap<String, u64> {
    paths.iter().map(|p| ((*p).to_owned(), 1)).collect()
}

#[test]
fn one_inventory_is_assessed_against_the_current_contract_limit() {
    let sizes = archkeel_facts::data::file_sizes::FileSizes {
        lines: BTreeMap::from([("src/large.ts".to_owned(), 150)]),
        unreadable: vec!["src/bad.ts".to_owned()],
        listing_error: None,
    };
    for (max, expected_findings) in [(100, 1), (200, 0)] {
        let mut nodes = crate::directory_tree_tests::authorized();
        nodes[0].1["rules"] = serde_json::json!([crate::rule_kind_tests::rule(
            "R",
            "limit",
            serde_json::json!({"metric": "physical_lines", "unit": "file", "source": {"include": ["src/**"]}, "max": max})
        )]);
        let model = crate::directory_tree_tests::model_set(&nodes, "src", |_| {}, |s| s);
        let spec = model
            .contract()
            .rules()
            .iter()
            .find_map(|rule| match rule {
                Rule::Limit(spec) => Some(spec),
                _ => None,
            })
            .unwrap();
        let found = assess(spec, Some(&sizes), None);
        assert_eq!(found.files.len(), expected_findings);
        assert_eq!(found.holds.len(), 1);
    }
}

#[test]
fn a_selection_cannot_pass_without_a_complete_representable_sum() {
    let mut nodes = crate::directory_tree_tests::authorized();
    nodes[0].1["rules"] = serde_json::json!([crate::rule_kind_tests::rule(
        "TOTAL",
        "limit",
        serde_json::json!({"metric": "physical_lines", "unit": "selection", "source": {"include": ["src/**"]}, "max": 10})
    )]);
    let model = crate::directory_tree_tests::model_set(&nodes, "src", |_| {}, |s| s);
    let spec = model
        .contract()
        .rules()
        .iter()
        .find_map(|rule| match rule {
            Rule::Limit(spec) => Some(spec),
            _ => None,
        })
        .expect("the contract has a selection limit");
    let incomplete = FileSizes {
        lines: lines(&["src/a"]),
        listing_error: Some("Git could not list every source file".to_owned()),
        ..FileSizes::default()
    };
    let overflow = FileSizes {
        lines: BTreeMap::from([("src/a".to_owned(), u64::MAX), ("src/b".to_owned(), 1)]),
        ..FileSizes::default()
    };
    for (sizes, cause) in [
        (None, "no file size inventory"),
        (Some(&incomplete), "Git could not list every source file"),
        (Some(&overflow), "selection total is out of range"),
    ] {
        let assessment = assess(spec, sizes, None);
        assert!(assessment.files.is_empty());
        assert_eq!(
            assessment.holds,
            vec![Reason::MissingSource(cause.to_owned())]
        );
    }
}

#[test]
fn a_file_without_one_owner_is_unattributed_and_never_dropped() {
    let selected = lines(&["own", "mixed", "split", "none", "plain"]);
    let rows = [
        row("own", Some("a")),
        row("plain", Some("a")),
        // One module has no owner: the file must not count for `a`.
        row("mixed", Some("a")),
        row("mixed", None),
        // Two owners: the file belongs to neither.
        row("split", Some("a")),
        row("split", Some("b")),
        // `none` has no module row at all.
    ];
    let found = coverage(&rows, &selected, 2);
    assert_eq!(found.by_component, BTreeMap::from([("a".to_owned(), 2)]));
    assert_eq!((found.selected, found.read, found.unattributed), (7, 5, 3));
    assert_eq!(
        found.read,
        found.by_component.values().sum::<usize>() + found.unattributed
    );
}

#[test]
fn the_model_run_publishes_a_denominator_that_adds_up() {
    let mut nodes = crate::directory_tree_tests::authorized();
    nodes[0].1["rules"] = serde_json::json!([crate::rule_kind_tests::rule(
        "R",
        "limit",
        serde_json::json!({"metric": "physical_lines", "unit": "file", "source": {"include": ["src/**"]}, "max": 500})
    )]);
    let model = crate::directory_tree_tests::model_set(
        &nodes,
        "src",
        |_| {},
        |settings| {
            settings.with_file_sizes(BTreeMap::from([(
                "R".to_owned(),
                archkeel_facts::data::file_sizes::FileSizes {
                    lines: lines(&["src/data/local.ts", "src/data/remote.ts", "src/stray.ts"]),
                    unreadable: vec!["src/bad.ts".to_owned()],
                    listing_error: None,
                },
            )]))
        },
    );
    let spec = model
        .contract()
        .rules()
        .iter()
        .find_map(|rule| match rule {
            Rule::Limit(spec) => Some(spec),
            _ => None,
        })
        .expect("the contract has the file rule");
    let sizes = model.file_size("R");
    assert!(assess(spec, sizes, None).coverage.is_none());
    let found = assess(spec, sizes, Some(&model))
        .coverage
        .expect("a measured inventory");
    assert_eq!(found.by_component, BTreeMap::from([("data".to_owned(), 2)]));
    assert_eq!((found.selected, found.read, found.unattributed), (4, 3, 1));
}
