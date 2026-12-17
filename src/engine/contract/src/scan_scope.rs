// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The scan settings declared at a component boundary.

record!(
    pub(crate),
    /// The scan settings of one measurement boundary.
    ScanScope {
        /// The stated language. Collect validates its vocabulary when it uses this scope.
        language: String,
        /// The repository-relative source roots.
        roots: Vec<String>,
        /// The stated namespace.
        namespace: String,
        /// The repository-relative TypeScript configuration, when stated.
        tsconfig: Option<String>,
    }
);

#[cfg(test)]
#[path = "../tests/unit/scan_scope_tests.rs"]
mod tests;
