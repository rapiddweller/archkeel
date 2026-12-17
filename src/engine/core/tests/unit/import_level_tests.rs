// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The native contract at import level, for the tests that load it beside a TypeScript reply. The hand-written
//! tree holds no rule that needs symbol facts (a TypeScript reply is import level only).

use crate::engine::tests::{native_contract, native_rule_count, Nodes};

/// The native contract tree at import level.
pub(crate) fn import_level_contract() -> Nodes {
    native_contract()
}

/// The number of rules of the import-level native contract.
pub(crate) fn import_level_rule_count() -> usize {
    native_rule_count()
}
