// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind a method in expanded HIR to its written standard macro invocation (AD-2090).

use rustc_hir::def_id::{CrateNum, LocalDefId};
use rustc_hir::intravisit::{self, Visitor};
use rustc_hir::{Expr, ExprKind};
use rustc_middle::mir::{Body, TerminatorKind};
use rustc_middle::ty::TyCtxt;
use rustc_span::hygiene::{DesugaringKind, ExpnKind, MacroKind};
use rustc_span::{BytePos, Span, Symbol};
use std::collections::BTreeMap;

pub(crate) type Origins = BTreeMap<BytePos, Span>;

pub(crate) fn in_body(tcx: TyCtxt<'_>, owner: LocalDefId, mir: &Body<'_>) -> Origins {
    let standard = [
        tcx.lang_items().eq_trait(),
        tcx.lang_items().owned_box(),
        tcx.get_diagnostic_item(Symbol::intern("Path")),
    ]
    .map(|item| item.map(|id| id.krate));
    let mut walk = Walk {
        tcx,
        standard,
        sites: BTreeMap::new(),
    };
    if let Some(body) = tcx.hir_maybe_body_owned_by(owner) {
        walk.visit_expr(body.value);
    }
    // MIR can copy a call. A position with more than one candidate proves no link.
    let mut seen = BTreeMap::new();
    for block in mir.basic_blocks.iter() {
        if let TerminatorKind::Call { fn_span, .. } = block.terminator().kind {
            if let Some(Some((method, invocation))) = walk.sites.get(&fn_span.lo()) {
                if method.source_equal(fn_span) {
                    seen.entry(fn_span.lo())
                        .and_modify(|site| *site = None)
                        .or_insert(Some(*invocation));
                } else {
                    seen.insert(fn_span.lo(), None);
                }
            }
        }
    }
    seen.into_iter()
        .filter_map(|(start, site)| Some((start, site?)))
        .collect()
}

struct Walk<'tcx> {
    tcx: TyCtxt<'tcx>,
    standard: [Option<CrateNum>; 3],
    sites: BTreeMap<BytePos, Option<(Span, Span)>>,
}

impl<'tcx> Visitor<'tcx> for Walk<'tcx> {
    fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
        if let ExprKind::MethodCall(segment, _, _, method) = expr.kind {
            let name = segment.ident.span;
            if !name.from_expansion() && name.lo() == method.lo() {
                let at = self
                    .origin(expr, name)
                    .map(|invocation| (method, invocation));
                self.sites
                    .entry(name.lo())
                    .and_modify(|site| *site = None)
                    .or_insert(at);
            }
        }
        intravisit::walk_expr(self, expr);
    }
}

impl Walk<'_> {
    fn origin(&self, expr: &Expr<'_>, name: Span) -> Option<Span> {
        // A substituted expression can keep its original context. The enclosing HIR
        // expression still carries the expansion that placed it there.
        let parents = self.tcx.hir_parent_iter(expr.hir_id);
        let spans = parents
            .take_while(|(id, _)| id.owner == expr.hir_id.owner)
            .map(|(id, _)| self.tcx.hir_span(id));
        let mut origin = None;
        for span in std::iter::once(expr.span)
            .chain(spans)
            .filter(|s| s.from_expansion())
        {
            let invocation = span.source_callsite();
            if !invocation.contains(name) || invocation.source_equal(name) {
                continue;
            }
            if !self.standard_chain(span)
                || origin.is_some_and(|first: Span| !first.source_equal(invocation))
            {
                return None;
            }
            origin = Some(invocation);
        }
        origin
    }

    fn standard_chain(&self, mut span: Span) -> bool {
        let mut bang = false;
        while span.from_expansion() {
            let expansion = span.ctxt().outer_expn_data();
            match expansion.kind {
                ExpnKind::Macro(MacroKind::Bang, _)
                    if expansion
                        .macro_def_id
                        .is_some_and(|id| self.standard.contains(&Some(id.krate))) =>
                {
                    bang = true;
                }
                // Formatting adds this context to a written argument during lowering.
                ExpnKind::Desugaring(DesugaringKind::FormatLiteral { source: true }) => {}
                _ => return false,
            }
            span = expansion.call_site;
        }
        bang
    }
}
