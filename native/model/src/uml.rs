// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The UML input of a contract tree (AD-494).

use crate::reason::UmlGap;
use crate::uml_declared::UmlDeclared;

/// The input of the target row from the contract tree (AD-470, AD-494).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UmlTarget {
    /// The declared intent of the tree, which eval compares with the facts of the root.
    Compare(Box<UmlDeclared>),
    /// A cause that keeps the row UNKNOWN without a comparison.
    Gap(UmlGap),
}
