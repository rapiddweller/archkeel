// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The extra input of the Rust producer: the lock that Cargo reads beside a manifest.

use crate::source_inventory::ExtraInput;

/// Cargo reads the lock beside each `Cargo.toml`. Git often ignores it (#3005).
pub(crate) const CARGO_LOCK: ExtraInput = ExtraInput {
    next_to: "Cargo.toml",
    above: None,
    paths: &["Cargo.lock"],
};
