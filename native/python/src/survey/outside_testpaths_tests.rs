// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

fn paths(text: &str) -> Vec<String> {
    Ini::parse(text)
        .and_then(|ini| ini.testpaths("pytest"))
        .unwrap_or_default()
}

#[test]
fn an_ini_value_reads_words_and_continuation_lines() {
    let text = "[pytest]\naddopts = -q\ntestpaths = tests_ce\n    docs/tests ./more/\n[other]\ntestpaths = no\n";
    assert_eq!(paths(text), vec!["tests_ce", "docs/tests", "more"]);
}

#[test]
fn a_header_with_a_comment_still_changes_the_section() {
    let text = "[pytest]\ntestpaths = checks\n[product] # settings\ntestpaths = scripts\n";
    assert_eq!(paths(text), vec!["checks"]);
    assert_eq!(paths("[pytest] ; note\ntestpaths = a\n"), vec!["a"]);
}

#[test]
fn a_continuation_belongs_to_the_option_before_it() {
    let marker = "[pytest]\nmarkers =\n    testpaths: scripts\n";
    assert!(paths(marker).is_empty());
    let after = "[pytest]\ntestpaths = a\nmarkers =\n    b\n    c = d\n";
    assert_eq!(paths(after), vec!["a"]);
    let own = "[pytest]\ntestpaths =\n    checks\n\n    docs\n";
    assert_eq!(paths(own), vec!["checks", "docs"]);
}

#[test]
fn a_comment_line_is_no_continuation_and_no_option() {
    let text = "[pytest]\ntestpaths = a\n    # note\n    b\n; testpaths = z\n";
    assert_eq!(paths(text), vec!["a", "b"]);
}

#[test]
fn a_value_is_split_as_shlex_splits_it() {
    assert_eq!(
        shlex_split("checks\\ data"),
        Some(vec!["checks data".into()])
    );
    assert_eq!(
        shlex_split("'a b' \"c d\" e\\\"f"),
        Some(vec!["a b".into(), "c d".into(), "e\"f".into()])
    );
    assert_eq!(
        shlex_split("\"a\\\\b\" \"a\\nb\""),
        Some(vec!["a\\b".into(), "a\\nb".into()])
    );
    assert_eq!(shlex_split("''"), Some(vec![String::new()]));
    assert_eq!(shlex_split("a 'b"), None);
    assert_eq!(shlex_split("a\\"), None);
    assert_eq!(
        paths("[pytest]\ntestpaths = checks\\ data\n"),
        vec!["checks data"]
    );
    assert!(paths("[pytest]\ntestpaths = 'unclosed\n").is_empty());
}

#[test]
fn an_option_splits_at_equals_unless_the_name_holds_a_colon() {
    assert_eq!(split_option("a = b: c"), Some(("a".into(), "b: c".into())));
    assert_eq!(split_option("a: b = c"), Some(("a".into(), "b = c".into())));
    assert_eq!(split_option("plain"), None);
}

#[test]
fn a_file_that_iniconfig_refuses_gives_no_path() {
    assert!(Ini::parse("[pytest]\na = 1\na = 2\n").is_none());
    assert!(Ini::parse("[pytest]\n[pytest]\n").is_none());
    assert!(Ini::parse("[pytest]\nno separator\n").is_none());
    assert!(Ini::parse("    stray\n").is_none());
}

#[test]
fn a_glob_an_absolute_entry_and_a_parent_entry_name_no_path() {
    let entries: Vec<String> = ["tests/*", "/abs", "../up", "ok", ".", "a?b"]
        .iter()
        .map(|entry| (*entry).to_owned())
        .collect();
    assert_eq!(literal(&entries), vec!["ok"]);
}

#[test]
fn a_conftest_and_a_testpath_are_test_source_outside_the_roots() {
    let paths = vec!["tests_ce".to_owned()];
    assert!(is_outside_test_source("tests_ce/helpers.py", &paths));
    assert!(is_outside_test_source("elsewhere/conftest.py", &paths));
    assert!(is_outside_test_source("tests/a.py", &paths));
    assert!(!is_outside_test_source("tests_ce_other/a.py", &paths));
    assert!(!is_outside_test_source("scripts/patch.py", &paths));
}

#[test]
fn a_section_is_found_by_its_exact_name() {
    let ini = Ini::parse("[tool:pytest]\nx=1\n").unwrap();
    assert!(ini.has_section("tool:pytest"));
    assert!(!Ini::parse("[tool:pytester]\n")
        .unwrap()
        .has_section("tool:pytest"));
}

#[test]
fn a_continuation_after_a_header_is_refused() {
    assert!(Ini::parse("[pytest]\ntestpaths = checks\n[product]\n    scripts\n").is_none());
    assert!(Ini::parse("[pytest]\n    scripts\n").is_none());
}

#[test]
fn only_space_tab_cr_and_lf_split_a_value_and_python_space_trims_a_line() {
    assert_eq!(
        shlex_split("checks\u{a0}scripts"),
        Some(vec!["checks\u{a0}scripts".to_owned()])
    );
    assert_eq!(
        shlex_split("a\r\nb\tc"),
        Some(vec!["a".into(), "b".into(), "c".into()])
    );
    let text = "[pytest]\ntestpaths = a\n\u{a0}b\n";
    assert_eq!(paths(text), vec!["a", "b"]);
}

#[test]
fn a_line_breaks_where_python_splitlines_breaks_it() {
    assert_eq!(
        py_lines("a\r\nb\rc\u{c}d\u{85}e\u{2028}f\n"),
        vec!["a", "b", "c", "d", "e", "f"]
    );
    assert_eq!(py_lines("a\n\nb"), vec!["a", "", "b"]);
    // A form feed ends the header line: the next text is an option, not a header comment.
    assert!(paths("[pytest]\u{c}testpaths = scripts\n").len() == 1);
}

#[test]
fn an_option_before_the_first_header_is_refused() {
    assert!(Ini::parse("oops = 1\n[pytest]\ntestpaths = scripts\n").is_none());
    assert!(paths("oops = 1\n[pytest]\ntestpaths = scripts\n").is_empty());
}
