// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The file name of a contract node and the presence of an optional field.

/// The file name of a directory contract node.
pub const NODE_FILE: &str = ".archkeel.json";

closed_enum!(
    /// The original presence of an optional grammar field.
    FieldPresence {
        /// The document did not contain the field.
        Missing,
        /// The document contained the field with a null value.
        Null,
        /// The document contained a non-null value.
        Value,
    }
);
