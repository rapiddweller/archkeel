// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_source_deeper_than_the_tree_limit_is_not_parsed() {
    assert_eq!(bracket_depth(b"f([{}]) {}"), 3);
    let deep = format!("{}{}", "{".repeat(MAX_DEPTH + 1), "}".repeat(MAX_DEPTH + 1));
    assert!(Budget::default().charge(deep.as_bytes()).is_err());
    let flat = "{}".repeat(MAX_DEPTH + 1);
    assert!(Budget::default().charge(flat.as_bytes()).is_ok());
}

#[test]
fn a_word_run_is_one_token_and_punctuation_is_one_each() {
    assert_eq!(possible_tokens(b"var x = [1, 22];"), 9);
    assert_eq!(possible_tokens(b"  \n"), 0);
}

#[test]
fn the_total_bound_stops_the_source_that_passes_it() {
    let mut budget = Budget {
        total: 10,
        ..Budget::default()
    };
    assert!(budget.charge(b"0123456").is_ok());
    assert!(budget.charge(b"0123").is_err());
    assert!(budget.charge(b"012").is_ok());
}
