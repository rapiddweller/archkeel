// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The browser load sites of a scanned page, independent of the contract (AD-2460).

use serde::{Deserialize, Serialize};

/// One script entry or import reached from a page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum PageLoadTarget {
    /// A snapshot file at the written relative URL.
    File {
        /// The snapshot-relative URL path.
        path: String,
        /// The writer if the file lies outside the scan roots.
        outside_write: Option<PageWrite>,
    },
    /// A script in the page itself. No URL mapping is necessary.
    Inline {
        /// The writer at this inline script.
        write: Option<PageWrite>,
    },
    /// The collector cannot decide what the site loads or inspect its code.
    Unresolved(String),
}

/// The global writes of one loaded script (AD-2460).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageWrite {
    /// The window identity of the external file or inline script.
    pub id: String,
    /// The line of the first observed write.
    pub line: i64,
    /// All written global names, sorted and unique. An opaque name withholds the witness.
    pub global_names: Option<Vec<String>>,
}
