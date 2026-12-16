// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Test builder for `Cited`, whose fields are private. Only the `test-support` feature compiles it.
use crate::Cited;

/// An observed import citation for a test violation.
pub fn cited(
    import: Option<&str>,
    (source_module, target_module): (&str, &str),
    (source_component, target_component): (Option<&str>, Option<&str>),
    evidence: &[&str],
) -> Cited {
    Cited {
        possible: false,
        import: import.map(str::to_owned),
        source_module: source_module.to_owned(),
        target_module: target_module.to_owned(),
        source_component: source_component.map(str::to_owned),
        target_component: target_component.map(str::to_owned),
        evidence: evidence.iter().map(|row| (*row).to_owned()).collect(),
    }
}
