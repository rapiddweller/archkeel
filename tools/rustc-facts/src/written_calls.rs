// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The declaration selected by a written path to a specialized inherent impl.

use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_hir::intravisit::{self, Visitor};
use rustc_hir::{Expr, ExprKind, QPath};
use rustc_middle::ty::{TyCtxt, TyKind, TypeVisitableExt, TypeckResults};
use rustc_span::{FileName, Span};

use crate::items::absolute;
use crate::state::State;

struct Calls<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    types: &'tcx TypeckResults<'tcx>,
    module: u32,
    state: &'a mut State,
    lines: &'a mut Vec<String>,
}

fn position(state: &mut State, tcx: TyCtxt<'_>, span: Span) -> Option<(u32, usize, usize)> {
    if span.from_expansion() {
        return None;
    }
    let at = tcx.sess.source_map().lookup_char_pos(span.lo());
    if at.line == 0 || !matches!(at.file.name, FileName::Real(_)) {
        return None;
    }
    let file = absolute(&at.file.name.prefer_local_unconditionally().to_string());
    let rel = file.strip_prefix(&state.root)?;
    Some((state.names.text(rel), at.line, at.col.0))
}

impl Calls<'_, '_> {
    fn declaration(&mut self, callee: DefId) -> Option<String> {
        if self.tcx.def_kind(callee) != DefKind::AssocFn
            || !crate::body::inside(self.state, self.tcx, callee)
        {
            return None;
        }
        let implementation = self.tcx.inherent_impl_of_assoc(callee)?;
        let receiver = self
            .tcx
            .type_of(implementation)
            .instantiate_identity()
            .skip_norm_wip();
        let TyKind::Adt(receiver, args) = receiver.kind() else {
            return None;
        };
        if args.has_param()
            || !args
                .iter()
                .any(|arg| arg.as_type().is_some() || arg.as_const().is_some())
        {
            return None;
        }
        let ty = receiver.did();
        let ty_module = crate::selected::module_of(self.tcx, ty);
        // A body-local type can share its name with a different type in the enclosing module.
        if self.tcx.parent(ty) != ty_module {
            return None;
        }
        let ty_module = self.state.names.def(self.tcx, ty_module);
        let ty_name = self.state.names.text(self.tcx.item_name(ty).as_str());
        let span = self.tcx.def_ident_span(callee)?;
        let (file, line, col) = position(self.state, self.tcx, span)?;
        let module = crate::selected::module_of(self.tcx, callee);
        let module = self.state.names.def(self.tcx, module);
        Some(format!(
            "{file},{module},{ty_module},{ty_name},{{\"line\":{line},\"col\":{col}}}"
        ))
    }

    fn note(&mut self, span: Span, callee: Option<DefId>) {
        let Some((file, line, col)) = position(self.state, self.tcx, span) else {
            return;
        };
        // A non-inherent selection vetoes a receipt from a different unit at the same site.
        let declaration = callee.and_then(|id| self.declaration(id));
        let declaration = declaration.as_deref().unwrap_or("null,null,null,null,null");
        let from = self.module;
        self.lines.push(format!(
            "{{\"k\":\"associated_call\",\"from\":{from},\"file\":{file},\"line\":{line},\"col\":{col},\"declaration\":[{declaration}]}}"
        ));
    }
}

impl<'tcx> Visitor<'tcx> for Calls<'_, 'tcx> {
    fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
        if let ExprKind::Call(callee, _) = expr.kind {
            self.path(callee);
        }
        intravisit::walk_expr(self, expr);
    }
}

impl Calls<'_, '_> {
    fn path(&mut self, callee: &Expr<'_>) {
        let ExprKind::Path(ref path) = callee.kind else {
            return;
        };
        if matches!(path, QPath::Resolved(None, path) if path.segments.len() == 1) {
            return;
        }
        let target = match self.types.qpath_res(path, callee.hir_id) {
            Res::Def(_, id) => Some(id),
            _ => None,
        };
        self.note(callee.span, target);
    }
}

pub(super) fn write(tcx: TyCtxt<'_>, state: &mut State, lines: &mut Vec<String>) {
    for owner in tcx.hir_body_owners() {
        if tcx.has_typeck_results(owner) {
            body(tcx, state, lines, owner);
        }
    }
}

fn body(tcx: TyCtxt<'_>, state: &mut State, lines: &mut Vec<String>, owner: LocalDefId) {
    let types = tcx.typeck(owner);
    let module = tcx.parent_module_from_def_id(owner).to_def_id();
    let module = state.names.def(tcx, module);
    Calls {
        tcx,
        types,
        module,
        state,
        lines,
    }
    .visit_body(tcx.hir_body_owned_by(owner));
}
