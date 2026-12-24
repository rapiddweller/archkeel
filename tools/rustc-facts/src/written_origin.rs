// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Attribute expanded sites to their authored source.

use rustc_crate_store::ExternCrateSource;
use rustc_hir::def_id::DefId;
use rustc_span::hygiene::{ExpnData, ExpnKind, MacroKind};
use rustc_span::{kw, BytePos, Span, Symbol};

use super::macros::Found;
use super::{Cause, Written};

/// A macro that calls itself repeats one written call. The first call stands for all of them.
fn first_call(mut call: Span) -> Span {
    while call.from_expansion() {
        let outer = call.ctxt().outer_expn_data().call_site;
        if !call.source_equal(outer) {
            break;
        }
        call = outer;
    }
    call
}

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
        let call = first_call(data.call_site);
        if self.macros.insert(call) {
            if let Some(author) = self.origin(caller, call) {
                self.operation(
                    author,
                    call,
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

    /// The author and the authored site of a use. A macro of another crate can write a use of
    /// workspace code (`assert_eq!`, `write!`). Its body is no authored source, so the call of the macro is
    /// the site. The resolved owner then decides if the use is a door (AD-2260 rule 1).
    pub(super) fn site_origin(&mut self, source: DefId, span: Span) -> Option<(DefId, Span)> {
        if let Some(author) = self.origin(source, span) {
            self.node = Some((span, span));
            return Some((author, span));
        }
        let site = self
            .outside_call(span)
            .and_then(|call| Some((self.origin(source, call)?, call)));
        match site {
            Some((_, call)) => self.node = Some((call, span)),
            None => self.found(span, Found::Unread),
        }
        site
    }

    /// The outermost call of the macros of other crates that wrote the span. A `for`, `?` or `await` in the
    /// body of a macro is code of the macro: in a macro of the workspace, its place in the body is the site.
    pub(super) fn outside_call(&mut self, mut span: Span) -> Option<Span> {
        let (mut call, mut desugared) = (None, None);
        while span.from_expansion() {
            let data = span.ctxt().outer_expn_data();
            span = data.call_site;
            let ExpnKind::Macro(kind, _) = data.kind else {
                desugared = Some(span);
                continue;
            };
            if crate::body::inside(self.state, self.tcx, data.macro_def_id?) {
                return call.or(desugared);
            }
            // Derived code belongs to the door of its type (AD-2260 rule 2).
            if kind == MacroKind::Derive {
                return None;
            }
            (call, desugared) = (Some(span), None);
        }
        call
    }

    pub(super) fn external_macro(&mut self, source: DefId, data: &ExpnData) {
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
        // The compiler locates only the first extern lookup of a crate. For the other calls, the definition
        // that it expanded proves the owner. A local module of the same name can re-export that macro and is a
        // door of its own, so a bound name keeps the row open.
        let krate = self.extern_binding(name).filter(|&krate| {
            (absolute && site.edition().at_least_rust_2018())
                || data.macro_def_id.is_some_and(|def| def.krate == krate)
                    && !self.bound_names.contains(&name)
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
