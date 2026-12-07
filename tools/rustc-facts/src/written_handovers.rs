// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Observe erased callbacks at the handover without resolving the value they carry.

use rustc_hir::def::{DefKind, Res};
use rustc_hir::{Expr, ExprKind};
use rustc_middle::ty::{self, Ty, TyCtxt};
use rustc_span::sym;

use super::Written;

fn pointee<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>) -> Option<Ty<'tcx>> {
    ty.builtin_deref(true).or_else(|| {
        let ty::Adt(adt, args) = ty.kind() else {
            return None;
        };
        (tcx.is_diagnostic_item(sym::Arc, adt.did()) || tcx.is_diagnostic_item(sym::Rc, adt.did()))
            .then(|| args.type_at(0))
    })
}

fn erased<'tcx>(mut ty: Ty<'tcx>, tcx: TyCtxt<'tcx>) -> bool {
    while let Some(next) = pointee(tcx, ty) {
        ty = next;
    }
    matches!(ty.kind(), ty::Dynamic(..) | ty::FnPtr(..))
}

/// A derive hands each field to a trait method as `&dyn Trait`: that coercion alone erases nothing.
/// The field is erased when its own type is a trait object behind a reference, a box or a count
/// (`Box<dyn Debug>`): the derived method then runs whatever the value holds. A derive never calls
/// through a fn pointer or a closure field, so only trait objects count there (AD-2260 rule 2:
/// the window is reported at the type door, AD-2616: an erased handover is a window).
fn erased_field<'tcx>(mut ty: Ty<'tcx>, tcx: TyCtxt<'tcx>) -> bool {
    while let Some(next) = pointee(tcx, ty) {
        ty = next;
    }
    matches!(ty.kind(), ty::Dynamic(..))
}

fn written_callback(types: &ty::TypeckResults<'_>, mut expr: &Expr<'_>) -> bool {
    while let ExprKind::AddrOf(_, _, inner) | ExprKind::Cast(inner, _) = expr.kind {
        expr = inner;
    }
    match expr.kind {
        ExprKind::Closure(_) => true,
        ExprKind::Path(ref path) => matches!(
            types.qpath_res(path, expr.hir_id),
            Res::Def(DefKind::Fn | DefKind::AssocFn, _)
        ),
        _ => false,
    }
}

impl<'tcx> Written<'_, 'tcx> {
    pub(super) fn handover(&mut self, expr: &'tcx Expr<'tcx>) {
        let at = expr.hir_id;
        let source = at.owner.def_id.to_def_id();
        if !self.analysis_pass {
            return;
        }
        let derived = crate::body::derived(self.tcx, source);
        let Some(types) = self.typeck(at) else {
            return;
        };
        let (callee, inputs) = match expr.kind {
            ExprKind::Call(callee, inputs) => {
                let constructor = matches!(types.expr_ty(callee).kind(), ty::FnDef(def, _)
                    if matches!(self.tcx.def_kind(*def), DefKind::Ctor(..)));
                if constructor {
                    return;
                }
                (None, inputs)
            }
            ExprKind::MethodCall(_, receiver, inputs, _) => (Some(receiver), inputs),
            _ => return,
        };
        let unknown: Vec<_> = callee
            .into_iter()
            .chain(inputs)
            .enumerate()
            .filter_map(|(index, input)| {
                let adjusted = types.expr_ty_adjusted(input);
                // A derived body is judged by the type of the field before the coercion.
                let hidden = if derived {
                    erased_field(types.expr_ty(input), self.tcx)
                } else {
                    erased(adjusted, self.tcx) && !written_callback(types, input)
                };
                let shown = if derived {
                    types.expr_ty(input)
                } else {
                    adjusted
                };
                hidden.then(|| (index, crate::names::type_path(shown)))
            })
            .collect();
        if !unknown.is_empty() {
            self.handovers
                .push((source, expr.span.source_callsite(), unknown));
        }
    }
}
