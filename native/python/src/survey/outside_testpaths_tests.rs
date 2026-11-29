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

fn tests(paths: &[&str], patterns: Option<&[&str]>, imported: &[&str], roots: &[&str]) -> Tests {
    let own = |items: &[&str]| {
        items
            .iter()
            .map(|item| (*item).to_owned())
            .collect::<Vec<_>>()
    };
    let mut names = HashSet::new();
    for name in imported {
        for (at, _) in name.match_indices('.') {
            names.insert(name[..at].to_owned());
        }
        names.insert((*name).to_owned());
    }
    Tests {
        config: Config {
            paths: own(paths),
            patterns: patterns.map(own),
        },
        imported: names,
        roots: own(roots),
    }
}

#[test]
fn a_conftest_and_a_collected_file_are_test_source_outside_the_roots() {
    let found = tests(&["tests_ce"], None, &[], &[]);
    assert!(found.is_test_source("tests_ce/test_helpers.py"));
    assert!(found.is_test_source("tests_ce/helpers_test.py"));
    assert!(found.is_test_source("tests_ce/conftest.py"));
    assert!(found.is_test_source("elsewhere/conftest.py"));
    assert!(found.is_test_source("tests/a.py"));
    assert!(!found.is_test_source("tests_ce_other/a.py"));
    assert!(!found.is_test_source("scripts/patch.py"));
}

#[test]
fn a_testpath_does_not_make_each_file_there_a_test() {
    // `src/` is read as `src`.
    assert_eq!(literal(&["src/".to_owned()]), vec!["src"]);
    let found = tests(&["src"], None, &[], &["src/app"]);
    assert!(!found.is_test_source("src/shim.py"));
    assert!(found.is_test_source("src/test_shim.py"));
    assert!(found.is_test_source("src/conftest.py"));
    assert!(!found.is_test_source("src/app/conftest.py"));
    assert!(!found.is_test_source("src/app/mod.py"));
    assert!(!tests(&["src"], None, &[], &[]).is_test_source("src/shim.py"));
}

#[test]
fn python_files_replaces_the_default_patterns() {
    let found = tests(&["checks"], Some(&["check_*.py"]), &[], &[]);
    assert!(found.is_test_source("checks/check_a.py"));
    assert!(!found.is_test_source("checks/helper.py"));
    let all = tests(&["checks"], Some(&["*.py"]), &[], &[]);
    assert!(all.is_test_source("checks/helper.py"));
    assert!(!tests(&["checks"], Some(&[]), &[], &[]).is_test_source("checks/helper.py"));
    assert!(!tests(&["checks"], Some(&["[ab].py"]), &[], &[]).is_test_source("checks/a.py"));
}

#[test]
fn a_file_that_production_imports_is_never_test_source() {
    let found = tests(
        &["src"],
        Some(&["*.py"]),
        &["shim", "pkg.sub.mod"],
        &["src/app"],
    );
    assert!(!found.is_test_source("src/shim.py"));
    assert!(!found.is_test_source("src/pkg/__init__.py"));
    assert!(!found.is_test_source("src/pkg/sub/mod.py"));
    assert!(!found.is_test_source("tests/shim.py"));
    assert!(found.is_test_source("src/other.py"));
}

#[test]
fn a_testpath_that_holds_a_root_classifies_no_file_in_it() {
    let found = tests(&["src/app"], Some(&["*.py"]), &[], &["src/app"]);
    assert!(!found.is_test_source("src/app/conftest.py"));
    assert!(!found.is_test_source("src/app/helper.py"));
    assert!(!tests(&["."], None, &[], &["."]).is_test_source("anything/conftest.py"));
}

#[test]
fn fnmatch_reads_star_and_question_mark() {
    assert!(fnmatch("test_*.py", "test_a.py"));
    assert!(fnmatch("*_test.py", "a_test.py"));
    assert!(fnmatch("t?.py", "ta.py"));
    assert!(!fnmatch("test_*.py", "atest_a.py"));
    assert!(!fnmatch("*.py", "a.pyc"));
    assert!(fnmatch("*", "x"));
}

#[test]
fn python_files_is_read_from_an_ini_file() {
    let ini = Ini::parse("[pytest]\npython_files = check_*.py 'a b.py'\n").unwrap();
    assert_eq!(
        ini.option_words("pytest", "python_files"),
        Some(vec!["check_*.py".into(), "a b.py".into()])
    );
    assert_eq!(ini.option_words("pytest", "other"), None);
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

#[test]
fn test_source_near_a_retained_file_is_the_package_and_the_testpath() {
    let found = tests(&["checks"], None, &[], &[]);
    assert!(found.near("shim/__init__.py", "shim/conftest.py"));
    assert!(found.near("shim/__init__.py", "shim/deep/conftest.py"));
    assert!(!found.near("shim/__init__.py", "other/conftest.py"));
    assert!(found.near("run.py", "conftest.py"));
    assert!(!found.near("run.py", "deep/conftest.py"));
    assert!(found.near("checks/run.py", "checks/deep/a.py"));
    assert!(!found.near("tools/run.py", "checks/a.py"));
}
