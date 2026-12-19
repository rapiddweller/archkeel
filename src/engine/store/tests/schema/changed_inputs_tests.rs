// ArchKeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::collections::BTreeMap;
use std::fs;

use archkeel_store::{changed_inputs, ChangedInputs, StoreError, CURRENT_STORE_FORMAT};
use rusqlite::Connection;

use super::{write_sample_stores, TempRoot};

fn sample(tmp: &TempRoot) -> Result<(std::path::PathBuf, std::path::PathBuf), StoreError> {
    write_sample_stores(
        tmp.path(),
        &"a".repeat(64),
        &"b".repeat(64),
        &"c".repeat(64),
        &"d".repeat(64),
    )
}

#[test]
fn changed_inputs_compares_each_path_without_writing() {
    let tmp = TempRoot::new("changed-inputs").expect("create temp dir");
    let (base, _) = sample(&tmp).expect("write sample stores");
    assert_eq!(
        changed_inputs(&base, "/repo", &BTreeMap::new()).unwrap(),
        None
    );
    let unchanged = BTreeMap::from([
        ("b.py".to_owned(), "old-b".to_owned()),
        ("m.py".to_owned(), "old-m".to_owned()),
        ("z.py".to_owned(), "keep-z".to_owned()),
    ]);
    let conn = Connection::open(&base).unwrap();
    for (path, digest) in &unchanged {
        conn.execute(
            "INSERT INTO source(path, digest) VALUES (?1, ?2)",
            (path, digest),
        )
        .unwrap();
    }
    let mut live = unchanged.clone();
    live.remove("b.py");
    live.insert("a.py".to_owned(), "new-a".to_owned());
    live.insert("m.py".to_owned(), "new-m".to_owned());
    let bytes = fs::read(&base).unwrap();
    assert_eq!(changed_inputs(&base, "/repo", &unchanged).unwrap(), None);
    assert_eq!(
        changed_inputs(&base, "/repo", &live).unwrap(),
        Some(ChangedInputs {
            first_path: "a.py".into(),
            count: 3
        }),
    );
    live.remove("a.py");
    live.insert("zz.py".to_owned(), "new-zz".to_owned());
    assert_eq!(
        changed_inputs(&base, "/repo", &live).unwrap(),
        Some(ChangedInputs {
            first_path: "b.py".into(),
            count: 3
        }),
    );
    assert_eq!(fs::read(&base).unwrap(), bytes);
}

#[test]
fn changed_inputs_refuses_invalid_snapshots() {
    let tmp = TempRoot::new("invalid-inputs").expect("create temp dir");
    let (base, code) = sample(&tmp).expect("write sample stores");
    let conn = Connection::open(&base).unwrap();
    let live = BTreeMap::new();
    assert!(matches!(
        changed_inputs(&base, "/other", &live),
        Err(StoreError::InvalidInput(_))
    ));
    assert!(matches!(
        changed_inputs(&code, "/repo", &live),
        Err(StoreError::InvalidInput(_))
    ));
    conn.execute("UPDATE snapshot_meta SET complete = 0", [])
        .unwrap();
    assert!(matches!(
        changed_inputs(&base, "/repo", &live),
        Err(StoreError::InvalidInput(_))
    ));
    conn.execute(
        "UPDATE snapshot_meta SET complete = 1, format_version = 1",
        [],
    )
    .unwrap();
    assert!(matches!(
        changed_inputs(&base, "/repo", &live),
        Err(StoreError::InvalidInput(_))
    ));
    conn.execute(
        "UPDATE snapshot_meta SET format_version = ?1",
        [CURRENT_STORE_FORMAT],
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 1).unwrap();
    assert!(matches!(
        changed_inputs(&base, "/repo", &live),
        Err(StoreError::InvalidInput(_))
    ));
    conn.pragma_update(None, "user_version", CURRENT_STORE_FORMAT)
        .unwrap();
    conn.execute(
        "INSERT INTO source(path, digest) VALUES ('unknown.py', NULL)",
        [],
    )
    .unwrap();
    assert!(matches!(
        changed_inputs(&base, "/repo", &live),
        Err(StoreError::Sqlite(_))
    ));
}
