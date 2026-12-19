// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Target classification and module naming helpers for Cargo targets (#2914).

use archkeel_facts::cargo::CargoTargetKind;
use archkeel_source::paths::join;

pub(super) fn is_lib_target(kinds: &[CargoTargetKind]) -> bool {
    kinds
        .iter()
        .any(|k| matches!(k, CargoTargetKind::Lib | CargoTargetKind::ProcMacro))
}

pub(super) fn target_word(kinds: &[CargoTargetKind]) -> (&'static str, bool, bool) {
    if is_lib_target(kinds) {
        ("lib", false, false)
    } else if kinds.contains(&CargoTargetKind::Bin) {
        ("bin", false, true)
    } else if kinds.contains(&CargoTargetKind::CustomBuild) {
        ("build", false, true)
    } else if kinds.contains(&CargoTargetKind::Test) {
        ("test", true, false)
    } else if kinds.contains(&CargoTargetKind::Example) {
        ("example", true, false)
    } else if kinds.contains(&CargoTargetKind::Bench) {
        ("bench", true, false)
    } else {
        ("other", false, false)
    }
}

pub(super) fn is_default_main(dir: &str, rel: &str) -> bool {
    rel == join(dir, "src/main.rs")
}

pub(super) fn secondary(package: &str, word: &str, target_name: &str) -> String {
    let name: String = target_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if word == "build" {
        format!("{package}.build_script")
    } else {
        format!("{package}.{word}_{name}")
    }
}
