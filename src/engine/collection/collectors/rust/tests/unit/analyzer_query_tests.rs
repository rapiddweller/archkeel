// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the analyzer. The parallel queries give the serial answers, in the serial order.

use super::super::graph::{load, Plan};
use super::{answers, indexed, resolve, written_sites};

/// A crate of eight files whose calls reach into each other, so a target lies in another range.
fn plan() -> Plan {
    let mut files = vec![(
        "src/lib.rs".to_owned(),
        (0..8)
            .map(|n| format!("pub mod m{n};\n"))
            .collect::<String>(),
    )];
    for n in 0..8 {
        let next = (n + 1) % 8;
        files.push((
            format!("src/m{n}.rs"),
            format!(
                "pub fn f{n}() {{}}\npub fn g{n}() {{\n    crate::m{next}::f{next}();\n    f{n}();\n}}\n"
            ),
        ));
    }
    let json = serde_json::json!({
        "root": "/scan",
        "library": null,
        "test": false,
        "files": files,
        "crates": [{
            "ident": "app", "package": "app", "own": "app", "edition": archkeel_facts::cargo::CargoEdition::Rust2021,
            "features": [], "proc_macro": false, "dependencies": [],
            "roots": [{"rel": "src/lib.rs", "test": false, "library": true}]
        }]
    });
    serde_json::from_value(json).unwrap()
}

#[test]
fn the_parallel_answers_are_the_serial_answers_in_order() {
    let loaded = load(&plan()).unwrap();
    let files = indexed(&loaded, &loaded.host.analysis()).unwrap();
    let sites = written_sites(&loaded, &files).unwrap();
    assert_eq!(sites.len(), 16);
    let serial = resolve(&loaded.host.analysis(), &sites, &files).unwrap();
    assert_eq!(answers(&loaded).unwrap(), serial);
    // Each call names its one local function, also the one in the next file.
    assert!(serial.iter().all(|answer| answer.local.len() == 1));
}

/// A column counts characters, after an emoji and on a line after CRLF.
#[test]
fn a_position_counts_characters_on_its_line() {
    let line = "pub fn g() { let _ = \"\u{1f600}\"; caf\u{e9}(); }";
    let text = format!("pub fn caf\u{e9}() {{}}\r\n{line}\n");
    let json = serde_json::json!({
        "root": "/scan", "library": null, "test": false,
        "files": [["src/lib.rs", text]],
        "crates": [{
            "ident": "app", "package": "app", "own": "app", "edition": archkeel_facts::cargo::CargoEdition::Rust2021,
            "features": [], "proc_macro": false, "dependencies": [],
            "roots": [{"rel": "src/lib.rs", "test": false, "library": true}]
        }]
    });
    let loaded = load(&serde_json::from_value(json).unwrap()).unwrap();
    let found = answers(&loaded).unwrap();
    let call = line.find("caf\u{e9}(").unwrap() + "caf\u{e9}".len();
    let column = line[..call].chars().count();
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].site,
        ("src/lib.rs".to_owned(), 2, i64::try_from(column).unwrap())
    );
    assert_eq!(found[0].local[0].0, ("src/lib.rs".to_owned(), 1, 7));
}
