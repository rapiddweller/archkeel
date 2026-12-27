// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the interface rule reads the names that a statement writes. A named import and a
// named re-export carry the written name and its route; a namespace import, `export *` and a
// default import are not guessed (AD-2390).

use archkeel_facts::envelope::Reply;
use archkeel_facts::{ImportFact, IntoSection};
use archkeel_source::test_tree::Tree;

use crate::collect::tests::{reply, request};

/// One import record: the symbol, whether the name is known, the route, and whether it is complete.
type Row = (Option<String>, bool, Vec<String>, Option<bool>);

fn rows(reply: &Reply, from: &str) -> Vec<Row> {
    let imports = reply
        .facts
        .sections
        .iter()
        .find_map(ImportFact::records)
        .unwrap_or_default();
    let mut found: Vec<Row> = imports
        .iter()
        .filter(|record| {
            record.evidence_ids.iter().any(|id| {
                reply
                    .facts
                    .evidence
                    .iter()
                    .any(|e| &e.id == id && e.file == from)
            })
        })
        .map(|record| {
            let data = record.payload().data();
            (
                data.symbol.clone(),
                data.symbols_known,
                data.reexport_chain.clone().unwrap_or_default(),
                data.route_complete,
            )
        })
        .collect();
    found.sort();
    found
}

fn reply_of(files: &[(&str, &str)]) -> Reply {
    let mut all = vec![("tsconfig.json", "{}")];
    all.extend_from_slice(files);
    let tree = Tree::new(&all);
    reply(&request(&tree, true)).expect("a reply")
}

#[test]
fn a_named_import_carries_its_name_and_its_route() {
    let reply = reply_of(&[
        (
            "src/a.ts",
            "import { X } from './m';\nexport const a = X;\n",
        ),
        ("src/m.ts", "export const X = 1;\n"),
    ]);
    let want = (
        Some("X".to_owned()),
        true,
        vec!["shop.src.m_x2e_ts.X".to_owned()],
        Some(true),
    );
    assert_eq!(rows(&reply, "src/a.ts"), [want]);
}

#[test]
fn a_named_re_export_adds_one_hop_to_the_route_of_an_import() {
    let reply = reply_of(&[
        (
            "src/a.ts",
            "import { X } from './m';\nexport const a = X;\n",
        ),
        ("src/m.ts", "export { X } from './y';\n"),
        ("src/y.ts", "export const X = 1;\n"),
    ]);
    let found = rows(&reply, "src/a.ts");
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].2,
        ["shop.src.m_x2e_ts.X", "shop.src.y_x2e_ts.X"],
        "{found:?}"
    );
    assert_eq!(found[0].3, Some(true));
    // The re-export names X itself, so the record of `m.ts` is a named crossing too.
    let own = rows(&reply, "src/m.ts");
    assert_eq!(own[0].0.as_deref(), Some("X"));
}

#[test]
fn a_name_behind_export_star_has_a_route_through_the_hop() {
    let reply = reply_of(&[
        (
            "src/a.ts",
            "import { X } from './m';\nexport const a = X;\n",
        ),
        ("src/m.ts", "export * from './y';\n"),
        ("src/y.ts", "export const X = 1;\n"),
    ]);
    let found = rows(&reply, "src/a.ts");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].2, ["shop.src.m_x2e_ts.X", "shop.src.y_x2e_ts.X"]);
    assert_eq!(found[0].3, Some(true));
}

#[test]
fn a_namespace_import_is_one_record_for_each_exported_name() {
    let reply = reply_of(&[
        (
            "src/a.ts",
            "import * as ns from './m';\nexport const a = ns;\n",
        ),
        (
            "src/m.ts",
            "export const A = 1;\nexport function B() {}\nexport default 3;\nexport { A as C };\n",
        ),
    ]);
    let names: Vec<_> = rows(&reply, "src/a.ts")
        .into_iter()
        .map(|row| (row.0.unwrap_or_default(), row.1))
        .collect();
    assert_eq!(
        names,
        [("A", true), ("B", true), ("C", true), ("default", true)].map(|(n, k)| (n.to_owned(), k))
    );
}

#[test]
fn a_namespace_import_follows_export_star_and_leaves_default_out() {
    let reply = reply_of(&[
        (
            "src/a.ts",
            "import * as ns from './m';\nexport const a = ns;\n",
        ),
        ("src/m.ts", "export * from './y';\nexport const own = 1;\n"),
        ("src/y.ts", "export const X = 1;\nexport default 2;\n"),
    ]);
    let found = rows(&reply, "src/a.ts");
    let names: Vec<_> = found
        .iter()
        .map(|row| row.0.as_deref().unwrap_or(""))
        .collect();
    assert_eq!(names, ["X", "own"]);
    assert_eq!(found[0].2, ["shop.src.m_x2e_ts.X", "shop.src.y_x2e_ts.X"]);
}

#[test]
fn an_export_star_record_is_one_record_for_each_name_of_its_target() {
    let reply = reply_of(&[
        ("src/m.ts", "export * from './y';\n"),
        ("src/y.ts", "export const X = 1;\nexport const Z = 2;\n"),
    ]);
    let names: Vec<_> = rows(&reply, "src/m.ts")
        .into_iter()
        .map(|row| row.0.unwrap_or_default())
        .collect();
    assert_eq!(names, ["X", "Z"]);
}

#[test]
fn a_hop_that_cannot_be_read_leaves_the_route_incomplete() {
    let reply = reply_of(&[
        (
            "src/a.ts",
            "import * as ns from './m';\nexport const a = ns;\n",
        ),
        (
            "src/m.ts",
            "export * from 'not-installed-package';\nexport const own = 1;\n",
        ),
    ]);
    let found = rows(&reply, "src/a.ts");
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].0.clone(), found[0].1, found[0].3),
        (None, false, Some(false))
    );
}

#[test]
fn a_cycle_of_re_exports_ends() {
    let reply = reply_of(&[
        (
            "src/a.ts",
            "import * as ns from './m';\nexport const a = ns;\n",
        ),
        ("src/m.ts", "export * from './y';\nexport const M = 1;\n"),
        ("src/y.ts", "export * from './m';\nexport const Y = 1;\n"),
    ]);
    let names: Vec<_> = rows(&reply, "src/a.ts")
        .into_iter()
        .map(|row| row.0.unwrap_or_default())
        .collect();
    assert_eq!(names, ["M", "Y"]);
}

#[test]
fn only_a_named_type_import_can_supply_a_type_publication() {
    let reply = reply_of(&[
        (
            "src/a.ts",
            "import type D from './m'; import type { X } from './m';",
        ),
        (
            "src/m.ts",
            "export default class D {} export interface X {}",
        ),
    ]);
    let mut names: Vec<_> = reply
        .facts
        .sections
        .iter()
        .find_map(ImportFact::records)
        .unwrap()
        .iter()
        .map(|record| record.payload().data())
        .map(|import| (import.symbol.as_deref(), import.named_type_import))
        .collect();
    names.sort();
    assert_eq!(names, [(Some("X"), true), (Some("default"), false)]);
}

#[test]
fn a_default_import_names_default() {
    let reply = reply_of(&[
        ("src/a.ts", "import D from './m';\nexport const a = D;\n"),
        ("src/m.ts", "export default 1;\n"),
    ]);
    assert_eq!(rows(&reply, "src/a.ts")[0].0.as_deref(), Some("default"));
}
