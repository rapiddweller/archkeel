// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The contract node grammar, its validation and its projection.

pub(crate) mod declarations;
pub(crate) mod grants;
pub(crate) mod names;
pub(crate) mod node;
pub(crate) mod parse;
pub(crate) mod parts;
pub(crate) mod projection;
pub(crate) mod references;
pub(crate) mod rules;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "S3 calls the schema when Core reports the grammar"
    )
)]
pub(crate) mod schema;
pub(crate) mod semantic;
pub(crate) mod signatures;
#[cfg(test)]
#[path = "../../tests/unit/grammar/tests.rs"]
mod tests;
