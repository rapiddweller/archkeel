// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Repository file counts that do not depend on a language collector (AD-1870).

use std::collections::BTreeMap;

/// The measured source selection of each file size rule, keyed by its rule id.
pub type FileSizeInventory = BTreeMap<String, FileSizes>;

/// A measured source selection. Failed reads never stand for zero lines.
#[derive(Clone, Debug, Default, Eq, PartialEq, ::serde::Serialize, ::schemars::JsonSchema)]
pub struct FileSizes {
    /// The limit from the rule that selected these files.
    pub max_lines: u64,
    /// Each readable file, with its physical line count.
    pub lines: BTreeMap<String, u64>,
    /// Each selected path that the scan could not read as UTF-8.
    pub unreadable: Vec<String>,
    /// The reason the scan could not list every path, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listing_error: Option<String>,
}
