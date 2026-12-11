// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The evidence a closed scope needs when no unlisted element was observed (AD-747).
//!
//! A closed scope says that its owner holds no element of the listed kinds that the target does
//! not list. The core finds each unlisted element that the facts hold (`uml_scope_symbols.rs`).
//! When it finds none, the scope passes only if the facts also show that no other element can
//! exist. The scope selects the owner and kinds; the symbol table checks its inventory.

use archkeel_contract::TargetScope;

/// The prefix of each cause that keeps a closed scope without an unlisted element UNKNOWN.
const CAUSE: &str = "closed scope completeness";

pub(super) fn cause(detail: &str) -> String {
    format!("{CAUSE}: {detail}")
}

/// The owner of a closed scope that a member inventory can prove, or the cause that none can.
/// `owner` is `None` for a module, package or component scope: no fact states a complete
/// inventory of a module. No fact states a complete site inventory either.
pub(crate) fn kinds<'o>(owner: Option<&'o str>, item: &TargetScope) -> Result<&'o str, String> {
    let Some(owner) = owner else {
        return Err(cause("the facts state no complete module inventory"));
    };
    if !item.relationship_kinds().is_empty() {
        return Err(cause("the facts state no complete site inventory"));
    }
    if item.entity_kinds().is_empty() {
        return Err(cause("the scope lists no member kind"));
    }
    Ok(owner)
}
