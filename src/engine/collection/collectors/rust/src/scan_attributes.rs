// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the scan reads in an attribute: a path in its name, its tokens, its strings and the value
//! of `key = value`. The walker of `scan.rs` owns the facts; this file only fills them.

use super::state::{Concern, Walker};
use proc_macro2::Span;

pub(super) fn concern(walker: &mut Walker<'_>, reason: String, span: Span) {
    let site = walker.site(span);
    walker.out.concerns.push(Concern { reason, site });
}

pub(super) fn gate(walker: &mut Walker<'_>, attrs: &[syn::Attribute], what: &str, span: Span) {
    if let Some(reason) = crate::attrs::hidden_by(attrs, what) {
        concern(walker, reason, span);
    }
}
