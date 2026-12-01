// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Resolve the callable and implementation of an authored operation.

use rustc_hir::def::Res;
use rustc_hir::def_id::DefId;
use rustc_hir::{Expr, ExprKind};
use rustc_middle::traits::ImplSource;
use rustc_middle::ty::{self, TyCtxt, TypeVisitableExt};

use super::Written;

pub(super) fn selected<'tcx>(
    tcx: TyCtxt<'tcx>,
    env: ty::TypingEnv<'tcx>,
    def: DefId,
    args: ty::GenericArgsRef<'tcx>,
) -> Option<(DefId, Option<(DefId, ty::Ty<'tcx>)>)> {
    let args = tcx.erase_and_anonymize_regions(args);
    if let Some(trait_id) = tcx.trait_of_assoc(def) {
        if args.has_param() || args.has_infer() {
            return None;
        }
        let instance = ty::Instance::try_resolve(tcx, env, def, args).ok()??;
        let ty::InstanceKind::Item(callee) = instance.def else {
            return None;
        };
        let trait_ref = ty::TraitRef::from_assoc(tcx, trait_id, args);
        // A default method names the trait item. Only selection identifies the impl that uses it.
        let ImplSource::UserDefined(implementation) = tcx
            .codegen_select_candidate(env.as_query_input(trait_ref))
            .ok()?
        else {
            return None;
        };
        let implementation = implementation.impl_def_id;
        // A blanket impl owns its method; a substituted type does not.
        let impl_env = ty::TypingEnv::post_analysis(tcx, implementation);
        let self_ty = tcx.type_of(implementation).instantiate_identity();
        let self_ty = tcx.try_normalize_erasing_regions(impl_env, self_ty).ok()?;
        return Some((callee, Some((implementation, self_ty))));
    }
    let implementation = if let Some(implementation) = tcx.inherent_impl_of_assoc(def) {
        let args = args.truncate_to(tcx, tcx.generics_of(implementation));
        let self_ty = tcx.type_of(implementation).instantiate(tcx, args);
        Some((
            implementation,
            tcx.try_normalize_erasing_regions(env, self_ty).ok()?,
        ))
    } else {
        None
    };
    Some((def, implementation))
}

impl<'tcx> Written<'_, 'tcx> {
    pub(super) fn expression(&mut self, expr: &'tcx Expr<'tcx>) {
        let at = expr.hir_id;
        let Some(types) = self.typeck(at) else { return };
        let source = at.owner.def_id.to_def_id();
        let span = match expr.kind {
            ExprKind::MethodCall(segment, ..) => segment.ident.span,
            ExprKind::Binary(op, ..) => op.span,
            ExprKind::AssignOp(op, ..) => op.span,
            ExprKind::Unary(..) | ExprKind::Index(..) | ExprKind::Call(..) => expr.span,
            ExprKind::Field(_, ident) => ident.span,
            _ => {
                self.origin(source, expr.span);
                return;
            }
        };
        let Some(source) = self.origin(source, span) else {
            return;
        };
        match expr.kind {
            ExprKind::Field(base, _) => {
                if let ty::Adt(adt, _) = types.expr_ty_adjusted(base).peel_refs().kind() {
                    let index = types.field_index(at);
                    let field = adt.non_enum_variant().fields[index].did;
                    self.operation(source, span, field, Some(adt.did()), None, true);
                }
            }
            ExprKind::Call(callee, _) => {
                if let ExprKind::Path(ref path) = callee.kind {
                    if matches!(types.qpath_res(path, callee.hir_id), Res::Def(..)) {
                        return;
                    }
                }
                if let ty::FnDef(def, args) = *types.expr_ty(callee).kind() {
                    self.instance(source, span, at, def, args, true);
                } else if !matches!(types.expr_ty(callee).kind(), ty::Closure(..)) {
                    self.unresolved(source, span, super::Cause::UnresolvedOperation);
                }
            }
            _ => match types.type_dependent_def_id(at) {
                Some(def) => self.instance(source, span, at, def, types.node_args(at), true),
                None if matches!(expr.kind, ExprKind::MethodCall(..)) => {
                    self.unresolved(source, span, super::Cause::UnresolvedOperation)
                }
                None => {}
            },
        }
    }
}
