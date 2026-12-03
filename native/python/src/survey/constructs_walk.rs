// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The state of one walk over the nodes of a module. A leaf: the walk and its call reader both use it.

use std::collections::{HashMap, HashSet};

use super::aliases::{Aliases, NamedCalls};
use super::ignores;
use super::records::Records;
use crate::survey::binders::Binders;

pub(super) struct Walk<'a> {
    pub(super) rows: Records<'a>,
    pub(super) binders: &'a Binders,
    pub(super) typing_shadowed: bool,
    pub(super) any_complete: bool,
    pub(super) calls: NamedCalls,
    pub(super) aliases: Aliases,
    /// The callee of each recorded site has no hidden use (#1537).
    pub(super) consumed: HashSet<(usize, usize)>,
    pub(super) comments: ignores::Comments,
    pub(super) module_comparison_bindings: HashMap<String, ComparisonOperand>,
    pub(super) local_comparison_bindings: HashMap<String, ComparisonOperand>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ComparisonOperand {
    StringLiteral,
    OtherWrittenForm,
    Unread,
}
