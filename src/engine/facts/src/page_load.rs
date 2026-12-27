// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The browser load sites of a scanned page, independent of the contract (AD-2460).

use serde::{Deserialize, Serialize};

use crate::data::RuntimeSite;

/// One script entry or import reached from a page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PageLoad {
    /// The page that starts the load graph.
    pub page: String,
    /// The file and line that request the load.
    pub source: String,
    /// The line in `source`.
    pub line: i64,
    /// The written URL, absent for inline code or a site without a literal URL.
    pub url: Option<String>,
    /// The result of examining the written load.
    pub target: PageLoadTarget,
}

/// What a site can load. A file mapping holds under static serving.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub enum PageLoadTarget {
    /// A snapshot file at the written relative URL.
    File {
        /// The snapshot-relative URL path.
        path: String,
        /// The operations if the file lies outside the scan roots.
        outside_writes: Vec<PageWrite>,
    },
    /// A script in the page itself. No URL mapping is necessary.
    Inline {
        /// The operations in this inline script.
        writes: Vec<PageWrite>,
    },
    /// The collector cannot decide what the site loads or inspect its code.
    Unresolved(String),
}

/// One global operation of a loaded script (AD-2460).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ::schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PageWrite {
    /// The identity of the operation in the external file or inline script.
    pub id: String,
    /// The approval label. Older observations have no label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_kind: Option<crate::data::RuntimeSiteKind>,
    /// The line of the operation.
    pub line: i64,
    /// The exact operation, absent where the collector lacks evidence.
    pub site: Option<RuntimeSite>,
}
