// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Attribute expanded sites to their authored source.

use rustc_hir::def_id::DefId;
use rustc_session::cstore::ExternCrateSource;
use rustc_span::hygiene::{ExpnData, ExpnKind};
use rustc_span::{kw, BytePos, Span, Symbol};

use super::{Cause, Written};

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
            return None;
        }
        if !span.from_expansion() {
            return Some(self.authored_owner(source));
        }
        let data = span.ctxt().outer_expn_data();
        let definition = data.macro_def_id?;
        let caller = self.authored_owner(source);
        if self.macros.insert(data.call_site) {
            if let Some(author) = self.origin(caller, data.call_site) {
                self.operation(
                    author,
                    data.call_site,
                    definition,
                    Some(definition),
                    None,
                    (true, None),
                );
                self.external_macro(author, &data);
            }
        }
        if !crate::body::inside(self.state, self.tcx, definition) {
            return None;
        }
        if span.source_equal(data.call_site) {
            self.unresolved(source, data.call_site, Cause::MacroGenerated);
            return None;
        }
        // The resolver binds a template path for each expansion in its caller (AD-349).
        Some(caller)
    }

    fn external_macro(&mut self, source: DefId, data: &ExpnData) {
        let ExpnKind::Macro(_, invocation) = data.kind else {
            return;
        };
        let site = data.call_site;
        let path = invocation.as_str();
        let absolute = path.starts_with("::");
        let head = site.lo() + BytePos(if absolute { 2 } else { 0 });
        let Some((name, _)) = path.trim_start_matches("::").split_once("::") else {
            return;
        };
        let name = Symbol::intern(name);
        if matches!(
            name,
            kw::Crate | kw::DollarCrate | kw::SelfLower | kw::Super
        ) {
            return;
        }
        let krate = self.extern_binding(name).filter(|&krate| {
            // A relative head can be shadowed. The compiler must locate the extern lookup at this site.
            (absolute && site.edition().at_least_rust_2018())
                || self.tcx.extern_crate(krate).is_some_and(|external| {
                    external.is_direct()
                        && matches!(external.src, ExternCrateSource::Path)
                        && external.span.lo() == head
                        && external.span.ctxt() == site.ctxt()
                })
        });
        if let Some(krate) = krate {
            self.external(
                source,
                site.with_lo(head).shrink_to_lo(),
                krate,
                Some(invocation),
            );
        } else if data
            .macro_def_id
            .is_some_and(|def| !crate::body::inside(self.state, self.tcx, def))
        {
            self.unresolved(source, site, Cause::UnresolvedBinding);
        }
    }
}
