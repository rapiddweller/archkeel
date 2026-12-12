// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The CPython names of the ruff operators and the parts of an f-string, for `ast.unparse`.
//!
//! The CPython node walk (`ast.walk`, `ast.iter_child_nodes`) is deleted: no reply reads it
//! (owner decision of 2026-12-01, AD-377 superseded).

pub(crate) mod fstring;
mod node;

pub(crate) use fstring::Piece;
pub(crate) use node::{bool_op, cmp_op, operator, unary_op};
