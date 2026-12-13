// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The state of one walk over the nodes of a module. A leaf: the walk and its call reader both use it.

use ruff_text_size::TextRange;
use std::collections::{HashMap, HashSet};

use super::aliases::{Aliases, NamedCalls};
use super::ignores;
use super::records::Records;
use crate::survey::binders::Binders;
use crate::survey::module_scopes::Scope;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Binding {
    Table,
    Selection,
    Other,
}

#[derive(Default)]
pub(super) struct Bindings {
    pub(super) current: HashMap<String, Binding>,
    pub(super) deferred: HashMap<String, Binding>,
}

pub(super) struct Walk<'a> {
    pub(super) rows: Records<'a>,
    pub(super) binders: &'a Binders,
    pub(super) types: super::annotation::Types<'a>,
    pub(super) calls: NamedCalls,
    pub(super) aliases: Aliases,
    /// The callee of each recorded site has no hidden use (#1537).
    pub(super) consumed: HashSet<TextRange>,
    pub(super) comments: ignores::Comments,
    pub(super) dispatch_bindings: Vec<Bindings>,
    pub(super) dispatch_condition: Option<bool>,
    pub(super) dispatch_scopes: Vec<Scope>,
}
