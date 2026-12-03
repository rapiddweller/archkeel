// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: `merge`. The records of a selected call (`sel`) hold two numbers that are no ids (AD-1136).

use super::{compact, load, merge};
use crate::repository::tests::scratch;
use std::collections::BTreeSet;

/// One raw file: a string table of `size` names and the records.
fn raw(size: usize, records: &[&str]) -> String {
    let names: Vec<String> = (0..size).map(|n| format!("\"m{n}\"")).collect();
    let mut lines = vec![
        "{\"k\":\"build\"}".to_owned(),
        format!("{{\"k\":\"str\",\"v\":[{}]}}", names.join(",")),
    ];
    lines.extend(records.iter().map(|r| (*r).to_owned()));
    format!(
        "{}\n{{\"k\":\"end\",\"lines\":{}}}\n",
        lines.join("\n"),
        lines.len()
    )
}

const LIB_SITE: &str =
    "{\"k\":\"sel\",\"from\":0,\"to\":1,\"impl\":2,\"file\":3,\"line\":7,\"col\":28}";
const TEST_SITE: &str =
    "{\"k\":\"sel\",\"from\":0,\"to\":1,\"impl\":2,\"file\":3,\"line\":90,\"col\":4}";

#[test]
fn unlocated_sites_keep_their_ordinal_through_the_merge() {
    let first = "{\"k\":\"door_unlocated\",\"from\":0,\"owner\":1,\"ordinal\":1}";
    let second = "{\"k\":\"door_unlocated\",\"from\":0,\"owner\":1,\"ordinal\":2}";
    let lib = raw(2, &[first, second]);
    let (_, records) = load(&merge(&lib, &[]).unwrap()).unwrap();
    assert_eq!(records.len(), 2);
    assert!(records
        .iter()
        .any(|record| record.contains("\"ordinal\":1")));
    assert!(records
        .iter()
        .any(|record| record.contains("\"ordinal\":2")));
    assert_eq!(load(&merge(&lib, &[&lib]).unwrap()).unwrap().1, records);
}

#[test]
fn a_selected_call_keeps_its_line_and_its_column_through_the_merge() {
    // The column is larger than the string table: an id recode would turn it into null.
    let lib = raw(4, &[LIB_SITE]);
    let (_, records) = load(&merge(&lib, &[]).unwrap()).unwrap();
    let [record] = records.as_slice() else {
        return assert_eq!(records.len(), 1);
    };
    assert!(record.contains("\"col\":28"), "{record}");
    assert!(record.contains("\"line\":7"), "{record}");
    // The merge writes ids again: the reader of the worker takes the same site.
    let again = load(&merge(&lib, &[&lib]).unwrap()).unwrap().1;
    assert_eq!(again, records);
}

#[test]
fn a_selected_call_of_a_test_unit_is_not_merged_into_the_library() {
    let lib = raw(4, &[LIB_SITE]);
    let test = raw(4, &[LIB_SITE, TEST_SITE]);
    let (_, records) = load(&merge(&lib, &[&test]).unwrap()).unwrap();
    assert_eq!(records.len(), 1, "{records:?}");
    assert!(
        records.iter().all(|r| r.contains("\"line\":7")),
        "{records:?}"
    );
}

const CALL: &str = "{\"k\":\"call\",\"from\":0,\"to\":null,\"callee\":2,\"file\":3,\"callee_file\":null,\"line\":7,\"col\":28}";

#[test]
fn a_resolved_call_of_a_test_unit_stays_in_the_merge_marked_as_test() {
    let lib = raw(4, &[]);
    let test = raw(4, &[CALL]);
    let (_, records) = load(&merge(&lib, &[&test]).unwrap()).unwrap();
    let [record] = records.as_slice() else {
        return assert_eq!(records.len(), 1);
    };
    assert!(record.contains("\"test\":true"), "{record}");
    assert!(record.contains("\"col\":28"), "{record}");
    let own = load(&merge(&raw(4, &[CALL]), &[]).unwrap()).unwrap().1;
    assert!(
        !own[0].contains("\"test\""),
        "the library unit keeps its call as it is"
    );
}

#[test]
fn a_written_test_use_keeps_its_test_role_in_the_merge() {
    let lib = raw(2, &[]);
    let site = r#"{"k":"door_site","from":0,"file":1,"line":7,"col":0,"end_line":7,"site":[2,0]}"#;
    let test = raw(2, &[site]);
    let (_, records) = load(&merge(&lib, &[&test]).unwrap()).unwrap();
    assert_eq!(records.len(), 1);
    assert!(records[0].contains("\"test\":true"));
}

/// A facts file as the driver writes it: build line, string table, records, end record.
fn raw_unit(crate_types: &str, strings: &[&str], records: &[&str]) -> String {
    let names: Vec<String> = strings.iter().map(|s| format!("\"{s}\"")).collect();
    let mut lines = vec![
        format!("{{\"k\":\"build\",\"crate_types\":[{crate_types}]}}"),
        format!("{{\"k\":\"str\",\"v\":[{}]}}", names.join(",")),
    ];
    lines.extend(records.iter().map(|r| r.to_string()));
    format!(
        "{}\n{{\"k\":\"end\",\"lines\":{}}}\n",
        lines.join("\n"),
        lines.len()
    )
}

#[test]
fn a_union_keeps_each_record_once_and_resolves_the_ids_of_each_file() {
    let lib = raw_unit(
        "\"lib\"",
        &["a::A", "a::B"],
        &["{\"k\":\"adt\",\"d\":0,\"fields\":[1],\"line\":4}"],
    );
    let test = raw_unit(
        "",
        &["a::B", "a::A", "a::T"],
        &[
            "{\"k\":\"adt\",\"d\":1,\"fields\":[0],\"line\":4}",
            "{\"k\":\"adt\",\"d\":2,\"fields\":[],\"line\":9}",
        ],
    );
    let both = merge(&lib, &[&test]).unwrap();
    let (build, records) = load(&both).unwrap();
    assert!(build.contains("\"lib\""));
    assert_eq!(records.len(), 2);
    assert!(records
        .iter()
        .any(|r| r.contains("\"k\":\"adt\"") && r.contains("a::T")));
    assert!(records
        .iter()
        .any(|r| r.contains("\"d\":\"a::A\"") && r.contains("\"fields\":[\"a::B\"]")));
    let again = merge(&both, &[&lib, &test]).unwrap();
    assert_eq!(load(&again).unwrap().1, records);
}

#[test]
fn a_cut_off_raw_file_is_not_merged() {
    let whole = raw_unit(
        "\"lib\"",
        &["a"],
        &["{\"k\":\"adt\",\"d\":0,\"fields\":[],\"line\":1}"],
    );
    let cut: Vec<&str> = whole.lines().collect();
    assert!(load(&cut[..cut.len() - 1].join("\n")).is_none());
    assert!(load(&whole.replace("\"lines\":3", "\"lines\":9")).is_none());
}

#[test]
fn a_test_unit_goes_into_its_library_unit_and_a_missing_or_cut_off_file_is_refused() {
    let dir = scratch("compact");
    let (rawdir, out) = (dir.join("raw"), dir.join("facts"));
    std::fs::create_dir_all(&rawdir).unwrap();
    let rec = "{\"k\":\"adt\",\"d\":0,\"fields\":[],\"line\":1}";
    let lib = raw_unit("\"lib\"", &["a::A"], &[rec]);
    std::fs::write(rawdir.join("a-1.jsonl"), &lib).unwrap();
    std::fs::write(
        rawdir.join("a-1-test.jsonl"),
        raw_unit(
            "",
            &["a::A", "a::T"],
            &[rec, "{\"k\":\"adt\",\"d\":1,\"fields\":[],\"line\":2}"],
        ),
    )
    .unwrap();
    std::fs::write(rawdir.join("old-9.jsonl"), "stale").unwrap();
    let units: BTreeSet<String> = ["a-1", "a-1-test"].map(String::from).into();
    assert!(compact(&rawdir, &out, &units).is_ok());
    assert_eq!(
        load(&std::fs::read_to_string(out.join("a-1.jsonl")).unwrap())
            .unwrap()
            .1
            .len(),
        2
    );
    assert!(std::fs::read_to_string(out.join("a-1-test.jsonl"))
        .unwrap()
        .contains("\"into\":\"a-1\""));
    assert!(!out.join("old-9.jsonl").exists());
    let missing: BTreeSet<String> = ["a-1", "b-2"].map(String::from).into();
    let result = compact(&rawdir, &out, &missing).err().map(|e| e.describe());
    assert!(result.unwrap().contains("unit b-2"));
    std::fs::write(
        rawdir.join("a-1.jsonl"),
        lib.replace("\"lines\":3", "\"lines\":4"),
    )
    .unwrap();
    assert!(compact(&rawdir, &out, &units)
        .err()
        .unwrap()
        .describe()
        .contains("end of unit a-1"));
}
