// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Compiler types and definitions at written quality sites (AD-2000).

use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::DefId;
use rustc_hir::intravisit::{self, Visitor};
use rustc_hir::{Expr, ExprKind, GenericArg, LangItem, QPath, Ty as HirTy};
use rustc_middle::ty::{Ty, TyCtxt, TyKind, TypeckResults};
use rustc_span::{sym, FileName, Span, Symbol};

use crate::state::State;

pub(crate) fn records(tcx: TyCtxt<'_>, state: &mut State) -> Vec<String> {
    let mut records = Vec::new();
    tcx.hir_visit_all_item_likes_in_crate(&mut Walk {
        tcx,
        types: None,
        state,
        records: &mut records,
    });
    for owner in tcx.hir_body_owners() {
        let mut walk = Walk {
            tcx,
            types: Some(tcx.typeck(owner)),
            state,
            records: &mut records,
        };
        walk.visit_body(tcx.hir_body_owned_by(owner));
    }
    records
}

struct Walk<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    types: Option<&'tcx TypeckResults<'tcx>>,
    state: &'a mut State,
    records: &'a mut Vec<String>,
}

impl Walk<'_, '_> {
    fn record(&mut self, kind: &str, span: Span) {
        if span.from_expansion() || span.is_dummy() {
            return;
        }
        let start = self.tcx.sess.source_map().lookup_char_pos(span.lo());
        if !matches!(start.file.name, FileName::Real(_)) {
            return;
        }
        let path = crate::items::relative(
            &self.state.root,
            &start.file.name.prefer_local_unconditionally().to_string(),
        );
        if std::path::Path::new(&path).is_absolute() {
            return;
        }
        let file = self.state.names.text(&path);
        let kind = self.state.names.text(kind);
        let end = self.tcx.sess.source_map().lookup_char_pos(span.hi());
        self.records.push(format!(
            "{{\"k\":\"quality\",\"file\":{file},\"form\":{kind},\"line\":{},\"col\":{},\"end_line\":{},\"end_col\":{}}}",
            start.line, start.col.0, end.line, end.col.0,
        ));
    }
}

fn any(tcx: TyCtxt<'_>, value: Ty<'_>) -> bool {
    matches!(value.kind(), TyKind::Dynamic(bounds, _) if bounds.principal()
        .is_some_and(|bound| tcx.is_diagnostic_item(Symbol::intern("Any"), bound.def_id())))
}

fn boxed_any(tcx: TyCtxt<'_>, value: Ty<'_>) -> bool {
    matches!(value.kind(), TyKind::Adt(co, args) if co.is_box() && any(tcx, args.type_at(0)))
}

fn downcast(tcx: TyCtxt<'_>, method: DefId) -> bool {
    if tcx.def_kind(method) != DefKind::AssocFn {
        return false;
    }
    let name = tcx.item_name(method);
    let names = [
        "downcast",
        "downcast_ref",
        "downcast_mut",
        "downcast_unchecked",
        "downcast_ref_unchecked",
        "downcast_mut_unchecked",
    ];
    names.iter().any(|word| name == Symbol::intern(word))
        && tcx
            .inherent_impl_of_assoc(method)
            .is_some_and(|implementation| {
                let owner = tcx
                    .type_of(implementation)
                    .instantiate_identity()
                    .skip_norm_wip();
                any(tcx, owner) || boxed_any(tcx, owner)
            })
}

fn pointer(value: Ty<'_>) -> bool {
    matches!(
        value.kind(),
        TyKind::RawPtr(..) | TyKind::FnPtr(..) | TyKind::FnDef(..)
    )
}

impl<'tcx> Visitor<'tcx> for Walk<'_, 'tcx> {
    fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
        let Some(types) = self.types else {
            return intravisit::walk_expr(self, expr);
        };
        match expr.kind {
            ExprKind::Cast(operand, _) => {
                let from = types.expr_ty(operand);
                let to = types.expr_ty(expr);
                let numeric = |value: Ty<'tcx>| value.is_integral() || value.is_floating_point();
                let kind = if pointer(from) || pointer(to) {
                    "rust_pointer_cast"
                } else if numeric(from) && numeric(to) {
                    "rust_numeric_cast"
                } else {
                    "rust_other_cast"
                };
                self.record(kind, expr.span);
            }
            ExprKind::Path(ref path) => {
                if let Res::Def(_, definition) = types.qpath_res(path, expr.hir_id) {
                    if self
                        .tcx
                        .intrinsic(definition)
                        .is_some_and(|intrinsic| intrinsic.name == sym::transmute)
                    {
                        self.record("rust_transmute", expr.span);
                    } else if downcast(self.tcx, definition) {
                        self.record("rust_downcast", expr.span);
                    }
                }
            }
            ExprKind::MethodCall(segment, _, _, _)
                if types
                    .type_dependent_def_id(expr.hir_id)
                    .is_some_and(|method| downcast(self.tcx, method)) =>
            {
                self.record("rust_downcast", segment.ident.span);
            }
            _ => {}
        }
        intravisit::walk_expr(self, expr);
    }

    fn visit_ty(&mut self, node: &'tcx HirTy<'tcx, rustc_hir::AmbigArg>) {
        if written_box(self.tcx, node) {
            self.record("rust_box_dyn_any", node.span);
        }
        intravisit::walk_ty(self, node);
    }
}

fn written_box(tcx: TyCtxt<'_>, node: &HirTy<'_, rustc_hir::AmbigArg>) -> bool {
    let rustc_hir::TyKind::Path(QPath::Resolved(None, path)) = node.kind else {
        return false;
    };
    let Res::Def(_, definition) = path.res else {
        return false;
    };
    if !tcx.is_lang_item(definition, LangItem::OwnedBox) {
        return false;
    }
    let Some(GenericArg::Type(inner)) = path
        .segments
        .last()
        .and_then(|segment| segment.args)
        .and_then(|args| args.args.first())
    else {
        return false;
    };
    let rustc_hir::TyKind::TraitObject(bounds, _) = inner.kind else {
        return false;
    };
    bounds.iter().any(|bound| {
        bound
            .trait_ref
            .trait_def_id()
            .is_some_and(|id| tcx.is_diagnostic_item(Symbol::intern("Any"), id))
    })
}
