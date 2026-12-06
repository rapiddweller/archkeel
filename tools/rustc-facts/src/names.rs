// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The string table of one facts file: each distinct text has one integer id (AD-1047).

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{
    print::{with_no_trimmed_paths, with_no_visible_paths},
    TyCtxt,
};
use std::collections::HashMap;

/// Texts with their ids. An id is the index in the table that the file writes first.
pub(crate) struct Names {
    ids: HashMap<String, u32>,
    list: Vec<String>,
    defs: HashMap<DefId, u32>,
    /// Cargo can give a library and a binary the same rustc crate name.
    pub(crate) binary_root: Option<String>,
}

/// The canonical `crate::module::Item` text of a definition. Local and foreign items read alike.
pub(crate) fn path(tcx: TyCtxt<'_>, d: DefId) -> String {
    format!(
        "{}{}",
        tcx.crate_name(d.krate),
        tcx.def_path(d).to_string_no_crate_verbose()
    )
}

pub(crate) fn type_path(ty: impl std::fmt::Display) -> String {
    with_no_trimmed_paths!(with_no_visible_paths!(ty.to_string()))
}

impl Names {
    pub(crate) fn new() -> Self {
        Names {
            ids: HashMap::new(),
            list: Vec::new(),
            defs: HashMap::new(),
            binary_root: None,
        }
    }

    /// The id of a text. A new text gets the next id.
    pub(crate) fn text(&mut self, s: &str) -> u32 {
        if let Some(id) = self.ids.get(s) {
            return *id;
        }
        let id = self.list.len() as u32;
        self.list.push(s.to_string());
        self.ids.insert(s.to_string(), id);
        id
    }

    pub(crate) fn scoped_path(&self, tcx: TyCtxt<'_>, d: DefId) -> String {
        let path = path(tcx, d);
        match &self.binary_root {
            Some(root) if d.is_local() => format!("{root}\0{path}"),
            _ => path,
        }
    }

    /// The id of the canonical path of a definition. A cache saves the repeated formatting.
    pub(crate) fn def(&mut self, tcx: TyCtxt<'_>, d: DefId) -> u32 {
        if let Some(id) = self.defs.get(&d) {
            return *id;
        }
        let key = self.scoped_path(tcx, d);
        let id = self.text(&key);
        self.defs.insert(d, id);
        id
    }

    pub(crate) fn list(&self) -> &[String] {
        &self.list
    }
}
