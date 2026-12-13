// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The names and source identity of one compiler receipt.

use crate::names::Names;
use rustc_hir::def_id::DefId;
use std::collections::HashMap;

pub(crate) struct State {
    pub(crate) names: Names,
    pub(crate) workspace_defs: HashMap<DefId, bool>,
    pub(crate) files: HashMap<DefId, u32>,
    pub(crate) root: String,
    pub(crate) registry: String,
}

impl State {
    pub(crate) fn new(root: String, registry: String) -> Self {
        Self {
            names: Names::new(),
            workspace_defs: HashMap::new(),
            files: HashMap::new(),
            root,
            registry,
        }
    }
}
