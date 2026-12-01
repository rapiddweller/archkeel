// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Attribute expanded sites to their authored source.

use rustc_hir::def_id::DefId;
use rustc_span::Span;

use super::{Cause, Written};
use crate::selected::module_of;

impl Written<'_, '_> {
    fn authored_owner(&self, mut source: DefId) -> DefId {
        while self.tcx.def_span(source).from_expansion() {
            let Some(parent) = self.tcx.opt_parent(source) else {
                break;
            };
            source = parent;
        }
        source
    }

    pub(super) fn origin(&mut self, source: DefId, span: Span) -> Option<DefId> {
        if span.is_dummy() {
            let from = self.identity(module_of(self.tcx, source));
            self.lines.push(format!(
                r#"{{"k":"door_unlocated","from":{from},"cause":"unlocated_span"}}"#
            ));
            return None;
        }
        if !span.from_expansion() {
            return Some(self.authored_owner(source));
        }
        let data = span.ctxt().outer_expn_data();
        let definition = data.macro_def_id?;
        if self.macros.insert(data.call_site) {
            let caller = self.authored_owner(source);
            if let Some(author) = self.origin(caller, data.call_site) {
                self.operation(
                    author,
                    data.call_site,
                    definition,
                    Some(definition),
                    None,
                    true,
                );
            }
        }
        if !crate::body::inside(self.state, self.tcx, definition) {
            return None;
        }
        if span.source_equal(data.call_site) {
            self.unresolved(source, data.call_site, Cause::MacroGenerated);
            return None;
        }
        Some(definition)
    }
}
