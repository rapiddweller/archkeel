// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::envelope::Profile;

#[test]
fn a_shared_registry_does_not_make_two_standard_libraries_equal() {
    let java = Profile::Java.analysis_capabilities();
    let kotlin = Profile::Kotlin.analysis_capabilities();
    assert_eq!(java.library(false), kotlin.library(false));
    assert_eq!(java.library(true).registry(), kotlin.library(false));
    assert_ne!(java.library(true), kotlin.library(true));
    assert_ne!(java.library(true), java.library(false));
}

/// Eval gives no UNKNOWN for a forbidden member read in such a language (#3220). A new language
/// must not join this list: state its member reads, or require its written sites.
#[test]
fn only_typescript_has_symbols_without_a_source_for_member_reads() {
    let silent: Vec<_> = Profile::ALL
        .iter()
        .copied()
        .filter(|profile| {
            let analysis = profile.analysis_capabilities();
            analysis.symbol_facts && !analysis.symbol_sites && !analysis.written_sites_required
        })
        .collect();
    assert_eq!(silent, [Profile::TypeScript]);
}
