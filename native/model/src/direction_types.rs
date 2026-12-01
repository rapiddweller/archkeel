// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The judgements shared by the direction and interface matchers.

use archkeel_contract::Component;
use archkeel_facts::door::UnresolvedCause;

use crate::imports::Import;

/// One written site whose compiler evidence is incomplete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenHold {
    /// The module that contains the written site.
    pub source: String,
    /// The name whose binding is missing, if known.
    pub name: Option<String>,
    /// The reason that the site cannot be decided.
    pub cause: UnresolvedCause,
    /// The evidence ids of the site.
    pub evidence: Vec<String>,
}

/// The judgement of one import that a rule names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Judged {
    /// The rule rejects the import.
    Fail,
    /// The rule accepts the import.
    Pass,
    /// The reply does not prove which names the import uses.
    Undecided,
}

/// One import between two components that a dependency rule judges.
#[derive(Clone, Copy, Debug)]
pub struct Crossing<'m> {
    /// The import that crosses.
    pub import: &'m Import,
    /// The component of the importing module.
    pub source: &'m Component,
    /// The component of the imported module.
    pub target: &'m Component,
    /// How the rule judged the crossing.
    pub judged: Judged,
    /// The missing compiler evidence for a written site.
    pub written_cause: Option<UnresolvedCause>,
}

/// A name that a re-export publishes outside its package (AD-608).
pub struct Publication<'m> {
    /// The re-export record.
    pub import: &'m Import,
    /// The component that publishes the name.
    pub component: &'m Component,
    /// The published name, `*` for an unresolved glob.
    pub name: &'m str,
    /// How the interface rule judged the publication.
    pub judged: Judged,
}
