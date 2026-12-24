// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: `type_reach.rs`. Each test changes one part of a matching binding.

use super::*;
use serde_json::json;

const RUSTC: &str = "rustc 1.97.0 (2d8144b78 2026-07-07)\nhost: aarch64-apple-darwin\n";

fn expected<'a>(config: &'a Config, units: &'a [String]) -> Expected<'a> {
    Expected {
        excludes_tests: false,
        navigation: false,
        rustc: RUSTC,
        driver_sha256: "d1",
        target_triple: "aarch64-apple-darwin",
        config,
        cargo_lock_sha256: "c1",
        units,
        members: Box::leak(Box::new(["a/".to_string()])),
    }
}

fn build(unit: &str, edit: impl FnOnce(&mut Value)) -> String {
    let mut line = json!({
        "k": "build", "schema": 1, "unit": unit, "test": unit.ends_with("-test"), "rustc": RUSTC,
        "driver_sha256": "d1", "target_triple": "aarch64-apple-darwin", "cfg": "default",
        "cfg_args": ["feature=\"x\""], "cargo_lock_sha256": "c1",
        "files": [["a/src/lib.rs", "h1"], ["gen/out.rs", "h9"]],
    });
    edit(&mut line);
    line.to_string()
}

/// A whole file: the build line, the string table, one record and the end record.
fn file(unit: &str, edit: impl FnOnce(&mut Value)) -> (String, String) {
    let text = format!(
        "{}\n{{\"k\":\"str\",\"v\":[]}}\n{{\"k\":\"end\",\"lines\":2}}\n",
        build(unit, edit)
    );
    (unit.to_string(), text)
}

fn units(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

fn scan() -> Scanned {
    [("a/src/lib.rs", "h1"), ("a/src/other.rs", "h2")]
        .into_iter()
        .map(|(path, sha)| (path.to_string(), Some(sha.to_string())))
        .collect()
}

impl Expected<'_> {
    fn verify(&self, files: &[(String, String)], scanned: &Scanned) -> Result<Facts, FactsRefusal> {
        let loaded = files.iter().cloned().collect();
        self.read(scanned, UnitFiles::Loaded(&loaded))
    }
}

fn field(result: Result<Facts, FactsRefusal>) -> String {
    match result {
        Err(why) => {
            assert_eq!(why.cause, RefusalCause::BindingMismatch);
            why.site.unwrap()
        }
        Ok(_) => "matched".to_string(),
    }
}

fn check(names: &[&str], files: &[(String, String)]) -> String {
    let (config, wanted) = (Config::Default, units(names));
    field(expected(&config, &wanted).verify(files, &scan()))
}

#[test]
fn a_matching_receipt_can_name_a_generated_file_and_omit_a_scanned_file() {
    assert_eq!(check(&["a-1"], &[file("a-1", |_| ())]), "matched");
}

#[test]
fn a_receipt_member_must_be_in_the_checked_workspace() {
    let files = [file("a-1", |v| v["member_dir"] = json!("a"))];
    assert_eq!(check(&["a-1"], &files), "matched");
    let files = [file("a-1", |v| v["member_dir"] = json!("outside"))];
    assert_eq!(check(&["a-1"], &files), "non_member:outside");
}

#[test]
fn a_scanned_file_with_another_hash_names_its_path() {
    let files = [file("a-1", |v| v["files"][0][1] = json!("h-old"))];
    assert_eq!(check(&["a-1"], &files), "source_file:a/src/lib.rs");
}

#[test]
fn a_scan_that_includes_tests_rejects_facts_that_exclude_registrations() {
    let config = Config::Default;
    let wanted = units(&["a-1", "a-1-test"]);
    let facts = [
        file("a-1", |_| ()),
        file("a-1-test", |v| {
            v["schema"] = json!(2);
            v["exclude_test_registrations"] = json!(true);
        }),
    ];
    let mut binding = expected(&config, &wanted);
    assert_eq!(
        field(binding.verify(&facts, &scan())),
        "test registration scope"
    );
    binding.excludes_tests = true;
    assert_eq!(field(binding.verify(&facts, &scan())), "matched");
}

#[test]
fn an_unknown_schema_is_a_refusal() {
    for schema in [json!(2), json!(0), json!("1"), Value::Null] {
        let files = [file("a-1", |v| v["schema"] = schema)];
        assert_eq!(check(&["a-1"], &files), "schema");
    }
}

#[test]
fn each_part_of_the_binding_is_checked() {
    for key in [
        "rustc",
        "driver_sha256",
        "target_triple",
        "cfg",
        "cargo_lock_sha256",
    ] {
        let files = [file("a-1", |v| v[key] = json!("other"))];
        assert_eq!(check(&["a-1"], &files), key);
    }
}

#[test]
fn the_config_is_the_one_that_the_scan_asks_for() {
    let (config, wanted) = (Config::AllFeatures, units(&["a-1"]));
    let result = expected(&config, &wanted).verify(&[file("a-1", |_| ())], &scan());
    assert_eq!(field(result), "cfg");
}

#[test]
fn a_cfg_that_is_no_feature_is_refused_so_that_another_config_cannot_pass_as_default() {
    for cfgs in [
        json!(["foo"]),
        json!(["feature=\"x\"", "bar"]),
        json!(["target_os=\"x\""]),
        Value::Null,
    ] {
        let files = [file("a-1", |v| v["cfg_args"] = cfgs)];
        assert_eq!(check(&["a-1"], &files), "cfg_args");
    }
}

#[test]
fn no_unit_is_a_refusal() {
    assert_eq!(check(&[], &[file("a-1", |_| ())]), "build");
}

#[test]
fn a_line_that_is_no_build_record_is_refused() {
    let text = "{\"k\":\"str\"}\n{\"k\":\"end\",\"lines\":1}\n".to_string();
    assert_eq!(check(&["a-1"], &[("a-1".to_string(), text)]), "build");
    let text = "not json\n{\"k\":\"end\",\"lines\":1}\n".to_string();
    assert_eq!(check(&["a-1"], &[("a-1".to_string(), text)]), "build");
}

#[test]
fn a_cut_off_file_and_a_file_without_an_end_record_are_refused() {
    let (unit, text) = file("a-1", |_| ());
    let lines: Vec<&str> = text.lines().collect();
    let cut = lines[..lines.len() - 2].join("\n");
    assert_eq!(check(&["a-1"], &[(unit.clone(), cut)]), "end:a-1");
    let no_end = lines[..lines.len() - 1].join("\n");
    assert_eq!(check(&["a-1"], &[(unit.clone(), no_end)]), "end:a-1");
    let overflow = text.replace("\"lines\":2", "\"lines\":18446744073709551615");
    assert_eq!(check(&["a-1"], &[(unit.clone(), overflow)]), "end:a-1");
    let wrong = text.replace("\"lines\":2", "\"lines\":3");
    assert_eq!(check(&["a-1"], &[(unit, wrong)]), "end:a-1");
}

#[test]
fn an_expected_unit_without_a_file_is_refused_and_a_stale_file_is_ignored() {
    let stale = file("gone-9", |_| ());
    assert_eq!(check(&["a-1", "a-1"], &[file("a-1", |_| ())]), "unit:a-1");
    assert_eq!(
        check(&["a-1", "b-2"], &[file("a-1", |_| ()), stale.clone()]),
        "unit:b-2"
    );
    assert_eq!(check(&["a-1"], &[file("a-1", |_| ()), stale]), "matched");
}

#[test]
fn a_file_that_names_another_unit_is_refused() {
    let (_, text) = file("other-3", |_| ());
    assert_eq!(check(&["a-1"], &[("a-1".to_string(), text)]), "unit:a-1");
}

#[test]
fn a_unit_without_matching_test_provenance_is_refused() {
    for test in [Value::Null, json!(true)] {
        let files = [file("a-1", |v| v["test"] = test)];
        assert_eq!(check(&["a-1"], &files), "build");
    }
}

#[test]
fn one_bad_unit_refuses_the_whole_configuration() {
    let bad = file("a-1-test", |v| v["driver_sha256"] = json!("other"));
    assert_eq!(
        check(&["a-1", "a-1-test"], &[file("a-1", |_| ()), bad]),
        "driver_sha256"
    );
}

#[test]
fn a_directory_is_read_for_the_expected_units_only() {
    let (config, wanted) = (Config::Default, units(&["a-1", "b-2"]));
    let dir = std::env::temp_dir().join(format!("archkeel-type-reach-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a-1.jsonl"), file("a-1", |_| ()).1).unwrap();
    std::fs::write(dir.join("old-7.jsonl"), "stale").unwrap();
    assert_eq!(
        field(expected(&config, &wanted).read(&scan(), UnitFiles::Check(&dir))),
        "unit:b-2"
    );
    std::fs::write(dir.join("b-2.jsonl"), file("b-2", |_| ()).1).unwrap();
    assert!(expected(&config, &wanted)
        .read(&scan(), UnitFiles::Check(&dir))
        .is_ok());
    std::fs::remove_dir_all(&dir).unwrap();
}

fn receipts(runs: Vec<archkeel_facts::type_reach::CompilerRun>) -> CompilerReceipts {
    CompilerReceipts {
        rustc: RUSTC.to_owned(),
        driver_sha256: "d".repeat(64),
        target_triple: "aarch64-apple-darwin".to_owned(),
        cargo_lock_sha256: "c".repeat(64),
        members: vec!["a/".to_owned()],
        runs,
        analysis: AnalysisReceipts {
            runs: Vec::new(),
            complete: false,
            milliseconds: None,
        },
    }
}

#[test]
fn missing_receipts_say_why_and_never_give_empty_facts() {
    let why = read_receipts(&receipts(Vec::new()), &[], &scan(), false, false)
        .err()
        .unwrap();
    assert_eq!(why.cause, RefusalCause::NoConfiguration);
}

#[test]
fn a_descriptor_whose_facts_do_not_match_the_scan_names_the_field() {
    let dir =
        std::env::temp_dir().join(format!("archkeel-descriptor-facts-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("a-1.jsonl"),
        file("a-1", |v| v["files"][0][1] = json!("h-old")).1,
    )
    .unwrap();
    let mut input = receipts(vec![archkeel_facts::type_reach::CompilerRun {
        config: Config::Default,
        dir: dir.clone(),
        units: vec!["a-1".to_owned()],
    }]);
    input.driver_sha256 = "d1".to_owned();
    input.cargo_lock_sha256 = "c1".to_owned();
    let why = read_receipts(&input, &[], &scan(), false, false)
        .err()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(why.message.contains("file a/src/lib.rs"), "{why:?}");
}

#[test]
fn the_matrix_requires_each_configuration_and_unchanged_sources() {
    let source_file = "a/src/lib.rs";
    let tree = archkeel_source::test_tree::Tree::new(&[(source_file, "fn original() {}")]);
    let dir = std::path::PathBuf::from(tree.path());
    let mut source_tree = archkeel_source::SourceTree::new(&tree.path());
    // No compiler unit used the other listed source. Its absence cannot invalidate this one.
    let files = [source_file.to_owned(), "foreign/absent.rs".to_owned()];
    let driver = "d".repeat(64);
    let lock = "c".repeat(64);
    let hash = archkeel_facts::identity::sha256_hex(b"fn original() {}");
    let configs: Vec<_> = archkeel_facts::type_reach::matrix()
        .into_iter()
        .map(|config| {
            let name = config.cfg_name();
            let unit = format!("a-{name}");
            let (_, text) = file(&unit, |build| {
                build["files"] = json!([[source_file, hash]]);
                build["cfg"] = json!(name);
                build["driver_sha256"] = json!(driver);
                build["cargo_lock_sha256"] = json!(lock);
            });
            std::fs::write(dir.join(format!("{unit}.jsonl")), text).unwrap();
            archkeel_facts::type_reach::CompilerRun {
                config,
                dir: dir.clone(),
                units: vec![unit],
            }
        })
        .collect();
    let mut input = receipts(configs);
    let checked = announced(
        Some(Ok(&input)),
        &[],
        (false, false),
        &mut source_tree,
        &files,
    )
    .unwrap()
    .unwrap();
    assert_eq!(checked.0.len(), 3);
    std::fs::write(dir.join(source_file), "fn changed() {}").unwrap();
    let refused = announced(
        Some(Ok(&input)),
        &[],
        (false, false),
        &mut source_tree,
        &files,
    )
    .unwrap()
    .err()
    .expect("changed source must refuse compiler receipts");
    assert_eq!(refused.cause, RefusalCause::BindingMismatch);
    assert_eq!(refused.site.as_deref(), Some("source_file:a/src/lib.rs"));
    assert_eq!(source_tree.input_digest(source_file), Some(hash.as_str()));

    input.runs.pop();
    let scanned = BTreeMap::from([(source_file.to_owned(), Some(hash))]);
    let why = read_receipts(&input, &[], &scanned, false, false)
        .err()
        .unwrap();
    assert_eq!(why.cause, RefusalCause::BindingMismatch);
    assert_eq!(why.site.as_deref(), Some("cfg"));
}

#[test]
fn a_scanned_file_under_no_member_is_a_refusal() {
    // A path dependency in the repository tree that is no workspace member: the facts name its file.
    let files = [file("a-1", |v| {
        v["files"] = json!([["vendor/dep/src/lib.rs", "h5"]])
    })];
    let mut scanned = scan();
    scanned.insert("vendor/dep/src/lib.rs".to_string(), Some("h5".to_string()));
    let (config, wanted) = (Config::Default, units(&["a-1"]));
    let got = field(expected(&config, &wanted).verify(&files, &scanned));
    assert_eq!(got, "non_member:vendor/dep/src/lib.rs");
}

#[test]
fn a_feature_configuration_names_the_package_and_feature() {
    let config = Config::Feature {
        package: "app".to_string(),
        feature: "fb".to_string(),
    };
    assert_eq!(config.cfg_name(), "feature:app/fb");
}

#[test]
fn a_unit_counts_as_written_only_when_its_inventory_row_says_so() {
    let unit = |written: &str| {
        format!(
            "{{\"k\":\"build\"}}\n{{\"k\":\"str\",\"v\":[]}}\n\
             {{\"k\":\"indirect_inventory\",\"complete\":true{written}}}\n{{\"k\":\"end\",\"lines\":3}}\n"
        )
    };
    assert!(inventory_written(&unit(",\"written\":true")) == Some(true));
    assert!(inventory_written(&unit(",\"written\":false")) == Some(false));
    // A receipt of the old shape has no statement: it is not counted as written.
    assert!(inventory_written(&unit("")).is_none());
    assert!(inventory_written("{\"k\":\"build\"}\n").is_none());
}

#[test]
fn only_the_expected_release_units_can_supply_written_bindings() {
    use archkeel_facts::type_reach::{AnalysisRun, CompilerRun};
    let config = Config::Default;
    let wanted = units(&["app"]);
    let binding = expected(&config, &wanted);
    let mut analysis = receipts(Vec::new()).analysis;
    analysis.runs.push(AnalysisRun {
        run: CompilerRun {
            config: config.clone(),
            dir: Default::default(),
            units: wanted.clone(),
        },
        complete: true,
    });
    let unit = |inventory: Value| {
        format!(
            "{}\n{}\n{}\n{}\n{}\n",
            build("app", |_| ()),
            json!({"k":"str", "v":["app","a/src/lib.rs"]}),
            inventory,
            json!({"k":"door_bindings","m":0,"file":1,"key":0,"bindings":[]}),
            json!({"k":"end","lines":4}),
        )
    };
    let text = unit(json!({"k":"indirect_inventory","complete":true,"written":true}));
    let mut verified = [(
        config.clone(),
        BTreeMap::from([("app".to_owned(), text.clone())]),
    )];
    assert!(analysis_written(&analysis, &verified, &binding, &scan()).is_some());
    for inventory in [
        json!({"k":"indirect_inventory","complete":true,"written":false}),
        json!({"k":"indirect_inventory","complete":true}),
    ] {
        verified[0].1.insert("app".into(), unit(inventory));
        assert!(analysis_written(&analysis, &verified, &binding, &scan()).is_none());
    }
    // The driver and the collector each define `Found`. A value that only the driver knows stops the unit (#3053).
    let found = |value: &str| {
        let call = json!({"k":"macro_call","file":1,"line":1,"col":0,"found":["site", value]});
        text.replace(
            "{\"k\":\"end\",\"lines\":4}",
            &format!("{call}\n{}", json!({"k":"end","lines":5})),
        )
    };
    for (value, read) in [("unread", true), ("a_later_value", false)] {
        verified[0].1.insert("app".into(), found(value));
        assert_eq!(
            analysis_written(&analysis, &verified, &binding, &scan()).is_some(),
            read,
            "{value}"
        );
    }
    verified[0].1.insert("app".into(), text.clone());
    verified[0].1.insert("extra".into(), text);
    assert!(analysis_written(&analysis, &verified, &binding, &scan()).is_none());
    verified[0].1.remove("app");
    assert!(analysis_written(&analysis, &verified, &binding, &scan()).is_none());
}

#[test]
fn written_evidence_requires_a_nonempty_list_of_source_pairs() {
    for entries in [json!([]), json!([["a/src/lib.rs", "h1", "extra"]])] {
        let files = [file("a-1", |v| v["files"] = entries)];
        assert_eq!(check(&["a-1"], &files), "build");
    }
}

#[test]
fn unavailable_receipts_do_not_read_sources() {
    let tree = archkeel_source::test_tree::Tree::new(&[("a.rs", "fn a() {}")]);
    let mut source = archkeel_source::SourceTree::new(&tree.path());
    let files = ["a.rs".into()];
    let why = Unavailable::ToolchainMissing.refusal();
    assert!(announced(None, &[], (false, false), &mut source, &files).is_none());
    let refused = announced(Some(Err(&why)), &[], (false, false), &mut source, &files)
        .unwrap()
        .err()
        .unwrap();
    assert_eq!(
        refused.message,
        "the pinned Rust toolchain is not installed"
    );
    assert_eq!(refused.cause, why.cause);
    assert!(source.input_digest("a.rs").is_none());
    let empty = receipts(Vec::new());
    let refused = announced(Some(Ok(&empty)), &[], (false, false), &mut source, &files)
        .unwrap()
        .err()
        .unwrap();
    assert_eq!(refused.cause, RefusalCause::NoConfiguration);
    assert!(source.input_digest("a.rs").is_some());
}
