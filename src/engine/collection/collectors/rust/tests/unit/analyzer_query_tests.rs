// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the analyzer. The parallel queries give the serial answers, in the serial order.

use super::super::graph::{load, Plan};
use super::{answers, resolve, written_sites, Files};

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
            "ident": "app", "package": "app", "own": "app", "edition": "Rust2021",
            "features": [], "proc_macro": false, "dependencies": [],
            "roots": [{"rel": "src/lib.rs", "test": false, "library": true}]
        }]
    });
    serde_json::from_value(json).unwrap()
}

#[test]
fn the_parallel_answers_are_the_serial_answers_in_order() {
    let loaded = load(&plan()).unwrap();
    let files: Files<'_> = loaded
        .local
        .iter()
        .map(|(rel, id, text)| (*id, (rel.as_str(), text.as_str())))
        .collect();
    let sites = written_sites(&loaded, &files);
    assert_eq!(sites.len(), 16);
    let serial = resolve(&loaded.host.analysis(), &sites, &files).unwrap();
    assert_eq!(answers(&loaded).unwrap(), serial);
    // Each call names its one local function, also the one in the next file.
    assert!(serial.iter().all(|answer| answer.local.len() == 1));
}
