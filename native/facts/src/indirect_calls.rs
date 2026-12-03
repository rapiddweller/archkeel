// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The verified inventory of indirect Rust calls and callback handovers (AD-2260).

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// What makes a compiler site a runtime window.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum IndirectKind {
    /// rustc calls through a vtable. This includes `dyn Fn`.
    Virtual,
    /// rustc calls a function pointer.
    FnPointer,
    /// The project hands a callback to an outside or unresolved callee.
    CallbackHandover,
}

/// The caller and full source span that identify one indirect site.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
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

/// One runtime choice. No implementation target is implied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct IndirectCall {
    /// The exact caller and span.
    pub site: IndirectSite,
    /// The scan module proved to own the caller, when available.
    pub module: Option<String>,
    /// The kinds seen at the site across monomorphizations.
    pub kinds: BTreeSet<IndirectKind>,
    /// The fingerprint of the verified sources and build inputs, when all are known.
    pub witness: Option<String>,
    /// The observed expression that an approval can bind to, if the compiler located it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_site: Option<crate::data::RuntimeSite>,
}

/// The receipt of the default production build, separate from the live rule inventory.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct IndirectCalls {
    /// Every unit completed, and each dynamic site was classified and bound to its owner.
    pub complete: bool,
    /// Elapsed release build time, when the build yielded a receipt.
    pub milliseconds: Option<u64>,
    /// The distinct workspace sites observed, even if part of the production inventory is missing.
    pub sites: Vec<IndirectCall>,
    /// Indirect calls inside library code that inlining placed in workspace units. A count only.
    pub external_sites: u64,
}
