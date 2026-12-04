// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The observed sites and contract relations used by direction and interface rules.

use archkeel_contract::Component;
use archkeel_facts::door::UnresolvedCause;

use archkeel_model::Import;

/// One import between two components and its relation to a grant or public entry.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Crossing<'m> {
    /// The import that crosses.
    pub(crate) import: &'m Import,
    /// The component of the importing module.
    pub(crate) source: &'m Component,
    /// The component of the imported module.
    pub(crate) target: &'m Component,
    /// Whether a contract entry covers the site. `None` means the binding evidence
    /// does not establish that relation.
    pub(crate) permission: Option<bool>,
    /// The missing compiler evidence for a written site.
    pub(crate) written_cause: Option<UnresolvedCause>,
}

/// A name that a re-export publishes outside its package (AD-608).
pub(crate) struct Publication<'m> {
    /// The re-export record.
    pub(crate) import: &'m Import,
    /// The component that publishes the name.
    pub(crate) component: &'m Component,
    /// The published name, `*` for an unresolved glob.
    pub(crate) name: &'m str,
    /// The name or its whole module appears in `public`.
    pub(crate) listed: bool,
    /// The record states one name, rather than an unresolved glob.
    pub(crate) name_known: bool,
}
