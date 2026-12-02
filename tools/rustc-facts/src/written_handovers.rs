// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read callback and trait object targets at the authored site.

use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::DefId;
use rustc_hir::{Expr, ExprKind};
use rustc_middle::traits::ImplSource;
use rustc_middle::ty::adjustment::{Adjust, PointerCoercion};
use rustc_middle::ty::{self, Ty, TyCtxt, TypeVisitableExt};
use rustc_span::{sym, Span};

use super::Written;
use crate::selected::module_of;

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

fn concrete_object<'tcx>(
    tcx: TyCtxt<'tcx>,
    env: ty::TypingEnv<'tcx>,
    types: &ty::TypeckResults<'tcx>,
    expr: &Expr<'tcx>,
) -> Option<(Ty<'tcx>, Ty<'tcx>)> {
    let mut before = types.expr_ty(expr);
    for adjustment in types.expr_adjustments(expr) {
        let after = adjustment.target;
        if matches!(adjustment.kind, Adjust::Pointer(PointerCoercion::Unsize)) {
            if let Some((source, target)) = pointee(tcx, before).zip(pointee(tcx, after)) {
                let (source, target) = tcx.struct_lockstep_tails_raw(source, target, |ty| {
                    tcx.try_normalize_erasing_regions(env, ty)
                        .unwrap_or_else(|_| ty.skip_normalization())
                });
                if matches!(target.kind(), ty::Dynamic(..))
                    && !erased(source, tcx)
                    && !source.has_param()
                    && !source.has_aliases()
                {
                    return Some((source, target));
                }
            }
        }
        before = after;
    }
    None
}

fn callback_type<'tcx>(
    tcx: TyCtxt<'tcx>,
    env: ty::TypingEnv<'tcx>,
    types: &ty::TypeckResults<'tcx>,
    mut expr: &'tcx Expr<'tcx>,
) -> (&'tcx Expr<'tcx>, Ty<'tcx>) {
    while let ExprKind::Cast(inner, _) = expr.kind {
        expr = inner;
    }
    let ty = types.expr_ty(expr).peel_refs();
    let ty = match ty.kind() {
        ty::Alias(alias) if alias.is_opaque() => tcx
            .try_normalize_erasing_regions(env, ty::Unnormalized::new(ty))
            .unwrap_or(ty),
        _ => ty,
    };
    (expr, ty)
}

impl<'tcx> Written<'_, 'tcx> {
    pub(super) fn handover(&mut self, expr: &'tcx Expr<'tcx>) {
        let at = expr.hir_id;
        let source = at.owner.def_id.to_def_id();
        if crate::body::derived(self.tcx, source) {
            return;
        }
        let Some(types) = self.typeck(at) else {
            return;
        };
        let env = ty::TypingEnv::post_analysis(self.tcx, at.owner.def_id);
        if let Some((concrete, object)) = concrete_object(self.tcx, env, types, expr) {
            if let Some(source) = self.origin(source, expr.span) {
                self.object_door(source, expr.span, env, concrete, object);
            }
        }
        let (callee, inputs) = match expr.kind {
            ExprKind::Call(callee, inputs) => {
                let callee = match *types.expr_ty(callee).kind() {
                    ty::FnDef(def, args) => Some((def, args)),
                    _ => None,
                };
                (callee, inputs.iter().collect::<Vec<_>>())
            }
            ExprKind::MethodCall(_, receiver, inputs, _) => (
                types
                    .type_dependent_def_id(at)
                    .map(|def| (def, types.node_args(at))),
                std::iter::once(receiver).chain(inputs).collect(),
            ),
            _ => return,
        };
        let mut unknown = false;
        for input in inputs {
            let (callback_expr, callback) = callback_type(self.tcx, env, types, input);
            match *callback.kind() {
                ty::FnDef(def, args) => {
                    // A qualified path keeps the named provider, including a re-export.
                    if !matches!(&callback_expr.kind, ExprKind::Path(path)
                        if matches!(types.qpath_res(path, callback_expr.hir_id), Res::Def(..)))
                    {
                        if let Some(source) = self.origin(source, input.span) {
                            self.bound_operation(source, input.span, input.hir_id, def, args, true);
                        }
                    }
                }
                ty::Closure(def, _) => {
                    if let Some(source) = self.origin(source, input.span) {
                        self.namespace(source, input.span, module_of(self.tcx, def));
                    }
                }
                _ => {
                    unknown |= erased(types.expr_ty_adjusted(input), self.tcx)
                        && concrete_object(self.tcx, env, types, input).is_none();
                }
            }
        }
        if self.linked && unknown && self.outside_callee(env, callee) {
            self.handovers.push((source, expr.span.source_callsite()));
        }
    }

    fn outside_callee(
        &mut self,
        env: ty::TypingEnv<'tcx>,
        callee: Option<(DefId, ty::GenericArgsRef<'tcx>)>,
    ) -> bool {
        let Some((def, args)) = callee else {
            return true;
        };
        if matches!(self.tcx.def_kind(def), DefKind::Ctor(..)) {
            return false;
        }
        let resolved = crate::resolved::resolve(self.tcx, env, (def, args));
        resolved.is_none_or(|(target, _)| !crate::body::inside(self.state, self.tcx, target))
    }

    fn object_door(
        &mut self,
        source: DefId,
        span: Span,
        env: ty::TypingEnv<'tcx>,
        concrete: Ty<'tcx>,
        object: Ty<'tcx>,
    ) {
        if let ty::Closure(def, _) = *concrete.kind() {
            self.namespace(source, span, module_of(self.tcx, def));
            return;
        }
        let ty::Dynamic(predicates, _) = object.kind() else {
            return;
        };
        let implementation = predicates.principal().and_then(|principal| {
            // Codegen selection needs a normalized trait reference without escaping binders.
            let trait_ref = self
                .tcx
                .instantiate_bound_regions_with_erased(principal.with_self_ty(self.tcx, concrete));
            let trait_ref = self
                .tcx
                .try_normalize_erasing_regions(env, ty::Unnormalized::new(trait_ref))
                .ok()?;
            if trait_ref.has_param() || trait_ref.has_infer() || trait_ref.has_escaping_bound_vars()
            {
                return None;
            }
            let ImplSource::UserDefined(implementation) = self
                .tcx
                .codegen_select_candidate(env.as_query_input(trait_ref))
                .ok()?
            else {
                return None;
            };
            Some(implementation.impl_def_id)
        });
        match *concrete.kind() {
            ty::Adt(adt, _) => {
                self.operation(
                    source,
                    span,
                    adt.did(),
                    Some(adt.did()),
                    implementation,
                    true,
                );
            }
            _ => {
                if let Some(def) = implementation {
                    self.namespace(source, span, module_of(self.tcx, def));
                }
            }
        }
    }
}
