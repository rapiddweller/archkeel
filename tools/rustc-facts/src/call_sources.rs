// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Statically selected HIR calls with source positions from the same compiler unit.

use crate::state::State;
use rustc_hir::def::DefKind;
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_hir::intravisit::{self, Visitor};
use rustc_hir::{Expr, ExprKind};
use rustc_middle::ty::{self, TyCtxt, TypeckResults};
use rustc_span::{FileName, Span};

pub(crate) fn read(tcx: TyCtxt<'_>, state: &mut State) -> Vec<String> {
    let mut rows = Vec::new();
    for owner in tcx.hir_body_owners() {
        let source = owner.to_def_id();
        if !callable(tcx, source) || crate::body::derived(tcx, source) {
            continue;
        }
        let Some(declaration) = declaration(tcx, state, source) else {
            continue;
        };
        let mut reader = Calls {
            tcx,
            owner,
            source: declaration,
            types: tcx.typeck(owner),
            state,
            rows: &mut rows,
        };
        reader.visit_body(tcx.hir_body_owned_by(owner));
    }
    rows.sort_unstable();
    rows.dedup();
    rows
}

fn callable(tcx: TyCtxt<'_>, def: DefId) -> bool {
    matches!(tcx.def_kind(def), DefKind::Fn | DefKind::AssocFn)
}

fn declaration(tcx: TyCtxt<'_>, state: &mut State, def: DefId) -> Option<String> {
    let span = tcx.def_ident_span(def)?;
    if span.from_expansion() {
        return None;
    }
    let position = position(tcx, state, span)?;
    let name = state.names.text(tcx.item_name(def).as_str());
    Some(format!("[{position},{name}]"))
}

fn position(tcx: TyCtxt<'_>, state: &mut State, span: Span) -> Option<String> {
    if span.is_dummy() {
        return None;
    }
    let map = tcx.sess.source_map();
    let start = map.lookup_char_pos(span.lo());
    let end = map.lookup_char_pos(span.hi());
    if !matches!(start.file.name, FileName::Real(_)) || start.file.name != end.file.name {
        return None;
    }
    let real = start.file.name.prefer_local_unconditionally().to_string();
    let path = crate::items::relative(&state.root, &real);
    if path.is_empty() || std::path::Path::new(&path).is_absolute() {
        return None;
    }
    let file = state.names.text(&path);
    Some(format!(
        "{file},{},{},{},{}",
        start.line, start.col.0, end.line, end.col.0
    ))
}

struct Calls<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    owner: LocalDefId,
    source: String,
    types: &'tcx TypeckResults<'tcx>,
    state: &'a mut State,
    rows: &'a mut Vec<String>,
}

impl<'tcx> Calls<'_, 'tcx> {
    fn record(&mut self, expr: &'tcx Expr<'tcx>) -> Option<()> {
        let (def, args, span) = match expr.kind {
            ExprKind::Call(callee, _) => {
                let ty::FnDef(def, args) = *self.types.expr_ty_adjusted(callee).kind() else {
                    return None;
                };
                (def, args.no_bound_vars()?, expr.span)
            }
            ExprKind::MethodCall(segment, ..) => (
                self.types.type_dependent_def_id(expr.hir_id)?,
                self.types.node_args(expr.hir_id),
                segment.ident.span,
            ),
            _ => return None,
        };
        let args = self.tcx.erase_and_anonymize_regions(args);
        let env = ty::TypingEnv::post_analysis(self.tcx, self.owner);
        let (target, _) = crate::resolved::resolve(self.tcx, env, (def, args))?;
        if !callable(self.tcx, target) || !crate::body::inside(self.state, self.tcx, target) {
            return None;
        }
        let target = declaration(self.tcx, self.state, target)?;
        let expanded = span.from_expansion();
        let authored = span.source_callsite();
        let site = position(self.tcx, self.state, authored)?;
        let excerpt: String = self
            .tcx
            .sess
            .source_map()
            .span_to_snippet(authored)
            .ok()?
            .chars()
            .take(240)
            .collect();
        let excerpt = self.state.names.text(&excerpt);
        self.rows.push(format!(
            "{{\"k\":\"compiler_call\",\"source\":{},\"target\":{target},\"site\":[{site},{excerpt}],\"macro_callsite\":{expanded}}}",
            self.source
        ));
        Some(())
    }
}

impl<'tcx> Visitor<'tcx> for Calls<'_, 'tcx> {
    fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
        self.record(expr);
        intravisit::walk_expr(self, expr);
    }
}
