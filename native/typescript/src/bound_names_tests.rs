// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the interface rule reads the names that a statement writes. A named import and a
// named re-export carry the written name and its route; a namespace import, `export *` and a
// default import are not guessed (AD-2390).

use archkeel_facts::envelope::Reply;
use archkeel_facts::{ImportFact, IntoSection};
use archkeel_snapshot::test_tree::Tree;
use archkeel_wire::protocol::Version;

use crate::collect::tests::{provenance, request};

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
            let data = record.data.data();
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
    crate::typed_reply(&request(&tree, true), provenance(), Version::V9).expect("a reply")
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
fn a_target_with_export_star_has_an_incomplete_route() {
    let reply = reply_of(&[
        (
            "src/a.ts",
            "import { X } from './m';\nexport const a = X;\n",
        ),
        ("src/m.ts", "export * from './y';\n"),
        ("src/y.ts", "export const X = 1;\n"),
    ]);
    assert_eq!(rows(&reply, "src/a.ts")[0].3, Some(false));
}

#[test]
fn a_namespace_import_and_export_star_name_no_symbol() {
    let reply = reply_of(&[
        (
            "src/a.ts",
            "import * as ns from './m';\nexport const a = ns;\n",
        ),
        ("src/m.ts", "export * from './y';\n"),
        ("src/y.ts", "export const X = 1;\n"),
    ]);
    let import = rows(&reply, "src/a.ts");
    assert_eq!((import[0].0.clone(), import[0].1), (None, false));
    let star = rows(&reply, "src/m.ts");
    assert_eq!((star[0].0.clone(), star[0].1), (None, false));
}

#[test]
fn a_default_import_names_default() {
    let reply = reply_of(&[
        ("src/a.ts", "import D from './m';\nexport const a = D;\n"),
        ("src/m.ts", "export default 1;\n"),
    ]);
    assert_eq!(rows(&reply, "src/a.ts")[0].0.as_deref(), Some("default"));
}
