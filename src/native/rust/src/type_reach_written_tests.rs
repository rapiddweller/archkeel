// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use serde_json::json;

#[test]
fn missing_origin_module_does_not_become_a_bound_entry() {
    let used = Use::Entry {
        module: "provider".into(),
        name: Some("Lang".into()),
        identity: "profile".into(),
        prefix: false,
        origin: Some(("missing".into(), "Profile".into())),
    };
    let modules = BTreeMap::from([("provider", "app.provider".into())]);
    assert_eq!(bind(&used, &modules), None);
}

#[test]
fn unresolved_sites_keep_distinct_compiler_and_missing_module_causes() {
    let names = [
        "module-key",
        "module",
        "file.rs",
        "mac",
        "missing-crate-id",
        "Hide",
        "derive-id",
    ]
    .map(str::to_owned);
    let mut written = Written::default();
    written
        .read(
            "door_bindings",
            &json!({"key": 0, "m": 1, "file": 2, "bindings": []}),
            &names,
            None,
        )
        .unwrap();
    written
        .read(
            "door_site",
            &json!({"from": 0, "file": 2, "line": 2, "col": 4,
                "end_line": 2, "site": null, "cause": "generic_or_virtual"}),
            &names,
            Some(SourceTarget::Bin),
        )
        .unwrap();
    written
        .read(
            "door_site",
            &json!({"from": 0, "file": 2, "line": 3, "col": 9,
                "end_line": 3, "site": [0, 3, 4, 5, 6, false, null]}),
            &names,
            Some(SourceTarget::Bin),
        )
        .unwrap();
    let (configuration, complete) = written.resolve(
        "default",
        &BTreeSet::from(["file.rs"]),
        |_, _| Some("app.module".into()),
        |_, _, _, _| "evidence".into(),
    );
    assert!(complete);
    assert_eq!(configuration.sites.len(), 2);
    assert_eq!(
        configuration.sites[1].used,
        Use::Unresolved(UnresolvedCause::MissingModuleBinding)
    );
    let site = &configuration.sites[0];
    assert_eq!(site.target_kind, Some(SourceTarget::Bin));
    assert_eq!(
        site.used,
        Use::Unresolved(UnresolvedCause::GenericOrVirtual)
    );
    assert_eq!(
        serde_json::from_str::<Use>(&serde_json::to_string(&site.used).unwrap()).unwrap(),
        site.used
    );
}

#[test]
fn unlocated_sites_are_separate_rows_and_not_a_whole_hold() {
    let names = vec![
        "key-a".into(),
        "app.a".into(),
        "a.rs".into(),
        "key-b".into(),
        "app.b".into(),
        "b.rs".into(),
    ];
    let mut written = Written::default();
    for (key, module, file) in [(0, 1, 2), (3, 4, 5)] {
        let record = json!({"key": key, "m": module, "file": file, "bindings": []});
        written
            .read("door_bindings", &record, &names, None)
            .unwrap();
    }
    written
        .read(
            "door_unlocated",
            &json!({"from": 0, "owner": 0, "ordinal": 1}),
            &names,
            None,
        )
        .unwrap();
    written
        .read(
            "door_unlocated",
            &json!({"from": 0, "owner": 0, "ordinal": 2}),
            &names,
            None,
        )
        .unwrap();
    let (configuration, complete) = written.resolve(
        "default",
        &BTreeSet::from(["a.rs", "b.rs"]),
        |module, _| Some(module.to_owned()),
        |file, _, _, _| file.to_owned(),
    );
    assert!(
        complete,
        "one unlocated site must not hold the whole inventory"
    );
    assert_eq!(
        configuration.sites.len(),
        2,
        "two rows for the unlocated sites"
    );
    let (row, other) = (&configuration.sites[0], &configuration.sites[1]);
    assert_eq!(row.source, "app.a");
    assert_eq!(row.used, Use::Unresolved(UnresolvedCause::UnlocatedSpan));
    assert_eq!(other.used, Use::Unresolved(UnresolvedCause::UnlocatedSpan));
    assert_ne!(row.identity, other.identity);
}

#[test]
fn old_or_unknown_causes_do_not_become_a_proved_site() {
    assert_eq!(
        read_use(&Value::Null, None, |_| None),
        Some(Use::Unresolved(UnresolvedCause::Unavailable))
    );
    assert_eq!(
        read_use(&Value::Null, Some(&json!("not_a_cause")), |_| None),
        None
    );
    assert_eq!(
        read_use(&Value::Null, Some(&json!(0)), |_| Some(
            "generic_or_virtual".into()
        )),
        Some(Use::Unresolved(UnresolvedCause::GenericOrVirtual))
    );
}
