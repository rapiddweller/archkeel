// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::collections::{HashMap, HashSet};
use std::path::Path;

use archkeel_source::test_tree::Tree;
use ruff_text_size::Ranged;

use super::{Types, WrittenBases};
use crate::module::Module;
use crate::parse::parse;
use crate::survey::declared::found::place;

fn failure(files: &[(&str, &str)]) -> Option<String> {
    let tree = Tree::new(files);
    let root = tree.path();
    let bases = WrittenBases::default();
    Types::read((Path::new(&root), Path::new("/sources")), &[], &[], &bases).err()
}

#[test]
fn a_missing_damaged_or_unknown_report_gives_no_types() {
    let index = "pyrefly.pysa.json";
    for (files, expected) in [
        (
            vec![("other.json", "{}")],
            "Pyrefly type report pyrefly.pysa.json",
        ),
        (
            vec![(index, "{\"format_version\": 1, \"mod")],
            "Pyrefly type report pyrefly.pysa.json",
        ),
        (
            vec![(index, "{\"format_version\": 2, \"modules\": {}}")],
            "Pyrefly type report format 2",
        ),
    ] {
        let found = failure(&files).unwrap();
        assert!(found.starts_with(expected), "{found}");
    }
    assert_eq!(
        failure(&[(index, "{\"format_version\": 1, \"modules\": {}}")]),
        None
    );
}

#[test]
fn written_bases_reuses_precomputed_class_slots_and_extracts_missing_ones() {
    let source = "class Box(dict):\n    __slots__ = ('fresh',)\n\ndef f():\n    class Inner(dict):\n        __slots__ = ('inner',)\n";
    let tree = parse(source).expect("valid source");
    let module = Module::new("m.py".to_owned(), "m".to_owned(), source.to_owned(), tree);
    let box_node = module.tree.body[0]
        .as_class_def_stmt()
        .expect("expected class");
    let func_node = module.tree.body[1]
        .as_function_def_stmt()
        .expect("expected function");
    let inner_node = func_node.body[0]
        .as_class_def_stmt()
        .expect("expected nested class");
    let box_key = place(&module.rel, box_node.name.range());
    let inner_key = place(&module.rel, inner_node.name.range());
    let cached = Some(HashSet::from(["cached".to_owned()]));
    let mut bases = WrittenBases::with_slots(HashMap::from([(box_key, cached.clone())]));
    bases.read(std::slice::from_ref(&module));
    assert_eq!(bases.slots.get(&box_key), Some(&cached));
    assert_eq!(
        bases.slots.get(&inner_key),
        Some(&Some(HashSet::from(["inner".to_owned()])))
    );
}
