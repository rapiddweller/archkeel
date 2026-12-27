// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What a run needs beyond the module and import facts (AD-512).
//!
//! The core derives one `Needs` value from the contract tree (`core/src/contract.rs`). A run
//! without a need builds no symbol table, so its reply part and its frame do not change. A new
//! reason to read the symbols, such as a rule kind or the drill-down of the report, is one new
//! variant of `Need`.

use std::collections::BTreeSet;

/// One reason of a run to read more facts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    /// The root contract has a UML target that the core compares (AD-494).
    UmlTarget,
    /// The contract has an `unused_public` rule: the core reads the public items (AD-670).
    UnusedPublic,
    /// The contract has an `interface_boundary` rule: the core reads public items for undeclared definitions.
    InterfaceBoundary,
    /// The contract has a `signature_conformity` rule: the core reads the signatures of the symbols.
    SignatureConformity,
    /// The contract has a `complete_requires` rule and restricts a member (`grant.uses`, a type of a
    /// granted signature, an `opaque` type, a projection, a planned item) or requires a use.
    GrantUses,
    /// The contract has a `complete_requires` rule using named constant grants.
    GrantConstants,
}

impl Need {
    /// True when this need reads the symbol, call and reference facts.
    fn symbols(self) -> bool {
        match self {
            Need::UmlTarget
            | Need::SignatureConformity
            | Need::GrantUses
            | Need::GrantConstants => true,
            Need::UnusedPublic | Need::InterfaceBoundary => false,
        }
    }
}

/// The needs of one run. The default is no need.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Needs {
    reasons: BTreeSet<Need>,
}

impl Needs {
    /// The needs of a run, from its reasons.
    pub fn from_reasons(needs: impl IntoIterator<Item = Need>) -> Self {
        Needs {
            reasons: needs.into_iter().collect(),
        }
    }

    /// True when a need of the run reads the symbol facts.
    pub fn symbols(&self) -> bool {
        self.reasons.iter().any(|need| need.symbols())
    }

    /// True when the run reads the public module-level items (AD-670).
    pub fn published(&self) -> bool {
        self.reasons.contains(&Need::UnusedPublic)
            || self.reasons.contains(&Need::InterfaceBoundary)
    }
}
