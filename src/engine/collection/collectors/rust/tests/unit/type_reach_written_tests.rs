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
        member: None,
        prefix: false,
        origin: Some(("missing".into(), "Profile".into())),
    };
    let modules = BTreeMap::from([("provider", "app.provider".into())]);
    assert_eq!(bind(&used, &modules), None);
}

const APP_FILE: &str = "crates/app/src/lib.rs";
const BASE_FILE: &str = "crates/base/src/lib.rs";

fn resolve(written: &Written, records: &mut BTreeMap<String, Evidence>) -> (Configuration, bool) {
    use crate::collect::tests::{APP, BASE, WORKSPACE};
    let files = [
        ("crates/Cargo.toml", WORKSPACE),
        ("crates/base/Cargo.toml", BASE),
        (BASE_FILE, ""),
        ("crates/app/Cargo.toml", APP),
        (APP_FILE, "pub fn f() {\n    g();\n}"),
    ];
    let tree = archkeel_source::test_tree::Tree::new(&files);
    let mut source = archkeel_source::SourceTree::new(&tree.path());
    let paths = files.map(|(path, _)| path.to_string());
    let root_path = tree.path();
    let workspace = crate::test_cargo::discover(&root_path, &mut source, &paths, "ns");
    let walked = crate::tree::walk(&mut source, &workspace, false);
    let index = crate::modules::index(&workspace, &walked.modules);
    written.resolve(
        "default",
        &BTreeSet::from([APP_FILE, BASE_FILE]),
        &index,
        records,
        &mut BTreeMap::new(),
        &BTreeMap::new(),
    )
}

#[test]
fn unresolved_sites_keep_distinct_compiler_and_missing_module_causes() {
    let names = [
        "module-key",
        "app",
        APP_FILE,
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
            None,
        )
        .unwrap();
    written
        .read(
            "door_site",
            &json!({"from": 0, "file": 2, "line": 3, "col": 9,
                "end_line": 3, "site": [0, 3, 4, 5, 6, false, null]}),
            &names,
            Some(SourceTarget::Bin),
            None,
        )
        .unwrap();
    let mut records = BTreeMap::new();
    let (configuration, complete) = resolve(&written, &mut records);
    assert!(complete);
    assert_eq!(configuration.sites.len(), 2);
    assert!(configuration
        .sites
        .iter()
        .any(|site| site.used == Use::Unresolved(UnresolvedCause::MissingModuleBinding)));
    let site = configuration
        .sites
        .iter()
        .find(|site| site.used == Use::Unresolved(UnresolvedCause::GenericOrVirtual))
        .unwrap();
    let at = &records[&site.evidence];
    assert_eq!(at.file, APP_FILE);
    assert_eq!((at.line, at.column, at.end_line), (2, 4, 2));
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
fn the_callback_marker_is_live_and_does_not_replace_the_cause() {
    let names = vec!["key".into(), "app".into(), APP_FILE.into()];
    let mut written = Written::default();
    let bindings = json!({"key": 0, "m": 1, "file": 2, "bindings": []});
    written
        .read("door_bindings", &bindings, &names, None, None)
        .unwrap();
    let mut row = json!({"from": 0, "file": 2, "line": 2, "col": 4,
        "end_line": 2, "site": null, "cause": "generic_or_virtual", "bound_callback": true});
    written.read("door_site", &row, &names, None, None).unwrap();
    row["cause"] = json!("unresolved_operation");
    written.read("door_site", &row, &names, None, None).unwrap();
    let (config, complete) = resolve(&written, &mut BTreeMap::new());
    assert!(complete);
    assert_eq!(config.sites.len(), 2);
    let callback = UnresolvedCause::BoundCallback;
    assert!(config
        .sites
        .iter()
        .any(|site| site.used == Use::Unresolved(callback)));
    assert!(config
        .sites
        .iter()
        .any(|site| site.used == Use::Unresolved(UnresolvedCause::UnresolvedOperation)));
    assert!(!UnresolvedCause::ALL.contains(&callback));
    assert_eq!(UnresolvedCause::parse("bound_callback"), None);
    assert_eq!(
        UnresolvedCause::parse(callback.as_str()),
        Some(UnresolvedCause::GenericOrVirtual)
    );
    let saved = serde_json::to_value(Use::Unresolved(callback)).unwrap();
    assert_eq!(saved, json!({"Unresolved":"generic_or_virtual"}));
    assert_eq!(
        serde_json::from_value::<Use>(saved).unwrap(),
        Use::Unresolved(UnresolvedCause::GenericOrVirtual)
    );
    assert!(serde_json::from_value::<Use>(json!({"Unresolved":"bound_callback"})).is_err());
}

#[test]
fn unlocated_sites_are_separate_rows_and_not_a_whole_hold() {
    let names = vec![
        "key-a".into(),
        "app".into(),
        APP_FILE.into(),
        "key-b".into(),
        "base_crate".into(),
        BASE_FILE.into(),
    ];
    let mut written = Written::default();
    for (key, module, file) in [(0, 1, 2), (3, 4, 5)] {
        let record = json!({"key": key, "m": module, "file": file, "bindings": []});
        written
            .read("door_bindings", &record, &names, None, None)
            .unwrap();
    }
    written
        .read(
            "door_unlocated",
            &json!({"from": 0, "owner": 0, "ordinal": 1}),
            &names,
            None,
            None,
        )
        .unwrap();
    written
        .read(
            "door_unlocated",
            &json!({"from": 0, "owner": 0, "ordinal": 2}),
            &names,
            None,
            None,
        )
        .unwrap();
    let mut records = BTreeMap::new();
    let (configuration, complete) = resolve(&written, &mut records);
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
    let at = &records[&row.evidence];
    assert_eq!(at.file, APP_FILE);
    assert_eq!((at.line, at.column, at.end_line), (1, 0, 1));
    assert_eq!(row.source, "ns.app");
    assert_eq!(row.used, Use::Unresolved(UnresolvedCause::UnlocatedSpan));
    assert_eq!(other.used, Use::Unresolved(UnresolvedCause::UnlocatedSpan));
    assert_ne!(row.identity, other.identity);
}

#[test]
fn an_unbuilt_gate_needs_matching_member_proof_in_each_receipt() {
    let features = BTreeMap::from([("app".to_owned(), BTreeSet::from(["probe".to_owned()]))]);
    let gate = |cfg: &str, members: &[Option<&str>]| {
        let names = [APP_FILE.to_owned(), cfg.to_owned()];
        let record = json!({"file": 0, "line": 2, "col": 4, "end_line": 2, "end_col": 17,
            "platform": false, "test": false, "built": false, "cfg": 1});
        let mut written = Written::default();
        for member in members {
            written
                .read("cfg_gate", &record, &names, None, *member)
                .unwrap();
        }
        written
    };
    let probe = r#"cfg(all(unix, feature = "probe"))"#;
    assert!(Written::unbuilt(&[gate(probe, &[Some("app")])], &features)
        .1
        .is_empty());
    for member in [None, Some("other")] {
        let combined = gate(probe, &[Some("app"), member]);
        assert_eq!(Written::unbuilt(&[combined], &features).1.len(), 1);
        let separate = [gate(probe, &[Some("app")]), gate(probe, &[member])];
        assert_eq!(Written::unbuilt(&separate, &features).1.len(), 1);
    }
    for unproven in [
        r#"cfg(any(unix, feature = "probe"))"#,
        r#"cfg(not(feature = "probe"))"#,
        r#"cfg_attr(unix, cfg(feature = "probe"))"#,
        r#"cfg(feature = "probe""#,
    ] {
        assert_eq!(
            Written::unbuilt(&[gate(unproven, &[Some("app")])], &features)
                .1
                .len(),
            1,
            "{unproven}",
        );
    }
}

#[test]
fn old_or_unknown_causes_do_not_become_a_proved_site() {
    assert_eq!(
        read_use(&Value::Null, None, &[]),
        Some(Use::Unresolved(UnresolvedCause::Unavailable))
    );
    assert_eq!(
        read_use(&Value::Null, Some(&json!("not_a_cause")), &[]),
        None
    );
    assert_eq!(read_use(&Value::Null, Some(&json!(0)), &[]), None);
    assert_eq!(
        read_use(
            &Value::Null,
            Some(&json!(0)),
            &["generic_or_virtual".into()]
        ),
        Some(Use::Unresolved(UnresolvedCause::GenericOrVirtual))
    );
}

#[test]
fn written_bindings_require_a_name_and_identity_from_the_table() {
    let names = ["written".into(), "compiler-id".into()];
    assert_eq!(
        read_bindings(
            &json!([[0, 1, true, 1, true, ["app", ["lib.rs", 1, 2]]]]),
            &names
        ),
        Some(vec![ModuleEntry {
            name: "written".into(),
            identity: "compiler-id".into(),
            exposed: true,
            original: "compiler-id".into(),
            reexport: true,
            publication: Some(("app".into(), ("lib.rs".into(), 1, 2)))
        }])
    );
    for malformed in [
        json!([[2, 1, true, 1, true, null]]),
        json!([[0, 2, true, 1, true, null]]),
        json!([[0, 1, true, 2, true, null]]),
        json!([[0, 1, true, 1, false, ["app", ["lib.rs", 1, 2]]]]),
        json!([[0, 1, true]]),
    ] {
        assert_eq!(read_bindings(&malformed, &names), None);
    }
}

#[test]
fn indexed_fields_keep_their_meaning_and_refuse_invalid_indices() {
    let names = [
        "written",
        "compiler-id",
        "provider",
        "route",
        "impl",
        "owner",
    ]
    .map(str::to_owned);
    let cases: [(Value, Use, &[&str]); 4] = [
        (
            json!([0, null, 2, 0, 1, false, [2, 0], 5]),
            Use::Entry {
                module: "provider".into(),
                name: Some("written".into()),
                identity: "compiler-id".into(),
                member: Some(Ok("owner".into())),
                prefix: false,
                origin: Some(("provider".into(), "written".into())),
            },
            &["/2", "/3", "/4", "/6/0", "/6/1", "/7"],
        ),
        (
            json!([1, null, 2, 0, 5, 1, false, true, [3], [2, 4], 0, false]),
            Use::Operation {
                module: Some("provider".into()),
                facade: Some("route".into()),
                name: "written".into(),
                owner: Some("owner".into()),
                callable: "compiler-id".into(),
                member: Some("written".into()),
                field: false,
                field_public: None,
                nominal: true,
                implementation: Some("impl".into()),
            },
            &["/2", "/3", "/4", "/5", "/8/0", "/9/0", "/9/1", "/10"],
        ),
        (
            json!([2, 0]),
            Use::Publication {
                name: "written".into(),
            },
            &["/1"],
        ),
        (
            json!([3, 0, 1, 3]),
            Use::External {
                krate: "written".into(),
                identity: "compiler-id".into(),
                macro_path: Some("route".into()),
            },
            &["/1", "/2", "/3"],
        ),
    ];
    for (row, expected, indices) in cases {
        assert_eq!(read_use(&row, None, &names), Some(expected));
        for index in indices {
            let mut malformed = row.clone();
            *malformed.pointer_mut(index).unwrap() = json!(names.len());
            assert_eq!(read_use(&malformed, None, &names), None, "{malformed}");
        }
    }
}

#[test]
fn operation_requires_the_compiler_field_discriminant() {
    let names = ["module", "Type", "owner", "field", "member"].map(String::from);
    let mut row = json!([1, 0, 0, 1, 2, 3, false, true, null, null, 4]);
    assert_eq!(read_use(&row, None, &names), None);
    let mut method = row.clone();
    method.as_array_mut().unwrap().push(json!(false));
    method[8] = json!([1]);
    let used = read_use(&method, None, &names).unwrap();
    assert_eq!(
        bind(&used, &BTreeMap::from([("module", "app.provider".into())])),
        None
    );
    row.as_array_mut().unwrap().push(json!(true));
    for public in [true, false] {
        let mut proven = row.clone();
        proven.as_array_mut().unwrap().push(json!(public));
        let used = read_use(&proven, None, &names).unwrap();
        assert!(
            matches!(used, Use::Operation { field_public: Some(value), .. } if value == public)
        );
    }
    let used = read_use(&row, None, &names).unwrap();
    let bound = bind(&used, &BTreeMap::from([("module", "app.provider".into())])).unwrap();
    assert_eq!(
        serde_json::to_value(bound).unwrap()["Operation"]["field"],
        true
    );
    for (index, bad) in [
        (4, json!(null)),
        (5, json!(2)),
        (7, json!(false)),
        (8, json!(0)),
        (9, json!([0, 0])),
        (10, json!(null)),
        (11, json!(1)),
    ] {
        let mut malformed = row.clone();
        malformed[index] = bad;
        assert_eq!(read_use(&malformed, None, &names), None, "{malformed}");
    }
}
