// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the collection keeps of each parsed file for the named import records: the names that
//! each import statement binds.

use std::collections::{BTreeMap, HashMap};

use crate::import_bindings::ImportBinding;
use crate::parse::Parsed;
use crate::source::FileSite;
use crate::symbols_types::FileDeclarations;

/// What one parsed file keeps.
pub(crate) struct Kept {
    pub has_error: bool,
    /// The names that its own `export` statements declare.
    pub locals: Vec<String>,
    /// `export = value`: the export set is a run-time value.
    pub equals: bool,
    /// The names that each import statement binds, by the line and column of the statement.
    pub bindings: HashMap<(i64, i64), Vec<ImportBinding>>,
    /// Syntactic symbol declarations and local export specifiers of the file.
    pub declarations: FileDeclarations,
    pub(crate) direct_calls: Option<crate::direct_calls::Module>,
}

impl Kept {
    pub(crate) fn from_parsed(parsed: &mut Parsed) -> Self {
        let mut bindings: HashMap<(i64, i64), Vec<ImportBinding>> = HashMap::new();
        for binding in std::mem::take(&mut parsed.syntax.import_bindings) {
            let at = (binding.span.line, binding.span.column);
            bindings.entry(at).or_default().push(binding);
        }
        Self {
            has_error: parsed.first_error.is_some(),
            locals: std::mem::take(&mut parsed.syntax.exports.names),
            equals: parsed.syntax.exports.equals,
            bindings,
            declarations: std::mem::take(&mut parsed.declarations),
            direct_calls: parsed.direct_calls.take(),
        }
    }
}

/// The cross-file input of the named import records.
#[derive(Default)]
pub(crate) struct Pending {
    pub(crate) code_index: bool,
    pub kept: BTreeMap<String, Kept>,
    /// Where each import record was written: the file, the line and the column of its statement.
    pub(crate) sites: HashMap<String, FileSite>,
    /// The settings of the project could not be read in full (`config.partial`).
    pub partial: bool,
    /// The requested bundler mode is active for these compiler settings.
    pub bundler: bool,
}
