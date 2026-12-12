// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The verified inventory of indirect Rust calls and callback handovers (AD-2260).

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The first data row of a unit receipt, after the header and the name table (AD-3415 item 5).
#[derive(Deserialize)]
#[serde(tag = "k")]
enum UnitRow {
    #[serde(rename = "indirect_inventory")]
    Inventory { written: bool },
}

/// Whether the unit receipt states that it wrote the written inventory. `None`: the first data row is not the
/// inventory, or it has no statement. The seal and the reader of the written facts both use this one read.
#[must_use]
pub fn inventory_written(text: &str) -> Option<bool> {
    let UnitRow::Inventory { written } = serde_json::from_str(text.lines().nth(2)?).ok()?;
    Some(written)
}

/// What makes a compiler site a runtime window.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    ::schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum IndirectKind {
    /// rustc calls through a vtable. This includes `dyn Fn`.
    Virtual,
    /// rustc calls a function pointer.
    FnPointer,
    /// The project hands over a callback whose target is unknown.
    CallbackHandover,
}

/// Compiler evidence at a runtime choice. These fields do not identify a runtime target.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ::schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CompilerOperation {
    /// A vtable call.
    Virtual {
        /// Compiler-observed receiver type.
        receiver: String,
        /// Compiler-observed trait method.
        method: String,
        /// Normalized method signature.
        signature: String,
    },
    /// A function pointer call.
    FnPointer {
        /// Normalized pointer signature.
        signature: String,
    },
    /// A handover of erased callbacks.
    CallbackHandover {
        /// The argument indices and adjusted types.
        arguments: Vec<(usize, String)>,
    },
}

/// The caller and full source span that identify one indirect site.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ::schemars::JsonSchema,
)]
pub struct IndirectSite {
    /// Compiler caller module, including the target root when the target is a binary.
    pub caller: String,
    /// The file that owns the caller.
    pub owner_file: String,
    /// The file that holds the span. An inlined call can cite an external file.
    pub file: String,
    /// Start line, counted from one.
    pub line: u64,
    /// Start column, counted from zero.
    pub col: u64,
    /// End line, counted from one.
    pub end_line: u64,
    /// End column, counted from zero.
    pub end_col: u64,
}

impl IndirectSite {
    /// The SHA-256 hex digest of this indirect call site's serialized JSON representation.
    pub fn digest(&self) -> Option<String> {
        Some(crate::identity::sha256_hex(&serde_json::to_vec(self).ok()?))
    }
}

/// One runtime choice. No implementation target is implied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ::schemars::JsonSchema)]
pub struct IndirectCall {
    /// The exact caller and span.
    pub site: IndirectSite,
    /// The scan module proved to own the caller, when available.
    pub module: Option<String>,
    /// The kinds seen at the site across monomorphizations.
    pub kinds: BTreeSet<IndirectKind>,
    /// The compiler facts, kept even when other facts at the site are incomplete.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub operations: BTreeSet<CompilerOperation>,
    /// The fingerprint of the operation text, enclosing item and compiler call facts.
    pub witness: Option<String>,
    /// The observed expression that an approval can bind to, if the compiler located it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_site: Option<crate::data::RuntimeSite>,
}

/// Identity checked on the compiler receipt before the producer uses its records.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompilerProvenance {
    /// The compiler version and host.
    pub rustc: String,
    /// The host target of the build.
    pub target_triple: String,
    /// The digest of the driver source.
    pub driver_sha256: String,
    /// The digest of the workspace lockfile.
    pub cargo_lock_sha256: String,
}

/// The receipt of the compiler analysis, separate from the live rule inventory.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ::schemars::JsonSchema)]
pub struct IndirectCalls {
    /// The verified producer and inputs, when any unit bound to the scan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<CompilerProvenance>,
    /// Every unit completed, and each dynamic site was classified and bound to its owner.
    pub complete: bool,
    /// Elapsed compiler analysis time, when the analysis yielded a receipt.
    pub milliseconds: Option<u64>,
    /// The distinct workspace sites observed, even if part of the inventory is missing.
    pub sites: Vec<IndirectCall>,
}

#[cfg(test)]
mod tests {
    use super::IndirectCalls;

    /// AD-3415 removed `external_sites`. An archive that an earlier core wrote still reads: serde skips the
    /// field (the type does not deny unknown fields). The new shape lacks it, so an earlier core that
    /// requires the field cannot read a new archive (see the PR text).
    #[test]
    fn an_inventory_with_the_removed_external_sites_field_still_reads() {
        let old = r#"{"complete":true,"milliseconds":5,"sites":[],"external_sites":56}"#;
        let calls: IndirectCalls = serde_json::from_str(old).unwrap();
        assert!(calls.complete && calls.sites.is_empty());
        let new = serde_json::to_string(&calls).unwrap();
        assert!(!new.contains("external_sites"), "{new}");
    }
}
