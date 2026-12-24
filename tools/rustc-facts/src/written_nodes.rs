// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! State the result of each expression, binding and statement for the macro call that wrote it.

use rustc_hir::attrs::lang_items::LangItem;
use rustc_hir::def_id::DefId;
use rustc_hir::{Expr, ExprKind, Node, Pat, PatKind, Stmt, StmtKind, UnOp};
use rustc_middle::ty::adjustment::{Adjust, DerefAdjustKind, PointerCoercion};
use rustc_middle::ty::{self, Ty, TypeckResults};
use rustc_span::hygiene::{DesugaringKind, ExpnKind};
use rustc_span::Span;
use std::collections::HashSet;

use super::macros::Found;
use super::{module_of, Cause, Written};

impl<'tcx> Written<'_, 'tcx> {
    pub(super) fn read_expression(&mut self, expr: &'tcx Expr<'tcx>) {
        let source = expr.hir_id.owner.def_id.to_def_id();
        match self.typeck(expr.hir_id) {
            Some(types) => {
                self.built_in(expr, types);
                self.conversions(source, expr, types);
                self.question(source, expr, types);
            }
            _ => self.found(expr.span, Found::Unread),
        }
        self.expression(expr);
    }

    /// Derived code belongs to the door of its type (AD-2260 rule 2). A macro call in the argument of an
    /// attribute is code of the author, also where a derive moves it into its impl.
    pub(super) fn derived(&self, source: DefId, span: Span) -> bool {
        crate::body::derived(self.tcx, source) && !self.in_call(span)
    }

    /// An operator is part of the language only without a method callee and on a type that the compiler
    /// handles. `expression` states each other operation.
    fn built_in(&mut self, expr: &Expr<'tcx>, types: &TypeckResults<'tcx>) {
        let primitive = |operand: &Expr<'tcx>| {
            let ty = types.expr_ty_adjusted(operand);
            ty.is_scalar() || ty.is_never()
        };
        let known = match expr.kind {
            ExprKind::Call(..) | ExprKind::MethodCall(..) => return,
            ExprKind::Field(base, _) => {
                if types.expr_ty_adjusted(base).peel_refs().is_adt() {
                    return;
                }
                true
            }
            _ if types.type_dependent_def_id(expr.hir_id).is_some() => return,
            ExprKind::Binary(_, left, right) | ExprKind::AssignOp(_, left, right) => {
                primitive(left) && primitive(right)
            }
            ExprKind::Unary(UnOp::Deref, base) => {
                let ty = types.expr_ty_adjusted(base);
                if ty.is_box() {
                    return self.found(expr.span, Found::StandardLibrary);
                }
                ty.is_ref() || ty.is_raw_ptr()
            }
            ExprKind::Unary(_, base) => primitive(base),
            ExprKind::Index(base, ..) => {
                matches!(
                    types.expr_ty_adjusted(base).kind(),
                    ty::Array(..) | ty::Slice(_)
                )
            }
            // No `_` arm: a new kind of rustc must fail the build of the driver, not count as language.
            ExprKind::ConstBlock(..)
            | ExprKind::Array(..)
            | ExprKind::Use(..)
            | ExprKind::Tup(..)
            | ExprKind::Lit(..)
            | ExprKind::Cast(..)
            | ExprKind::Type(..)
            | ExprKind::DropTemps(..)
            | ExprKind::Let(..)
            | ExprKind::If(..)
            | ExprKind::Loop(..)
            | ExprKind::Match(..)
            | ExprKind::Closure(..)
            | ExprKind::Block(..)
            | ExprKind::Assign(..)
            | ExprKind::Path(..)
            | ExprKind::AddrOf(..)
            | ExprKind::Break(..)
            | ExprKind::Continue(..)
            | ExprKind::Ret(..)
            | ExprKind::Become(..)
            | ExprKind::InlineAsm(..)
            | ExprKind::OffsetOf(..)
            | ExprKind::Struct(..)
            | ExprKind::Repeat(..)
            | ExprKind::Yield(..)
            | ExprKind::UnsafeBinderCast(..)
            | ExprKind::Err(..) => true,
        };
        self.found(
            expr.span,
            if known {
                Found::Language
            } else {
                Found::Unread
            },
        );
    }

    /// The compiler inserts an overloaded deref and a conversion to a trait object without an expression. The
    /// parent that asks for it can be code of a macro while the operand is code of the caller.
    fn conversions(&mut self, source: DefId, expr: &Expr<'tcx>, types: &TypeckResults<'tcx>) {
        let parent = self.tcx.hir_span(self.tcx.parent_hir_id(expr.hir_id));
        let element = matches!(
            self.tcx.parent_hir_node(expr.hir_id),
            Node::Expr(array) if matches!(array.kind, ExprKind::Array(_))
        );
        let mut from = types.expr_ty(expr);
        for step in types.expr_adjustments(expr) {
            let target = match step.kind {
                Adjust::Deref(DerefAdjustKind::Overloaded(_)) => {
                    from.peel_refs().ty_adt_def().map(|adt| adt.did())
                }
                // No gap for an array element: same result as a hand-written array, which #3059 questions.
                Adjust::Pointer(PointerCoercion::Unsize)
                    if element && trait_object(from).is_none() =>
                {
                    None
                }
                // The trait gets the value. Its impl is behind the door of the type (AD-2260 rule 2).
                Adjust::Pointer(PointerCoercion::Unsize) => trait_object(step.target),
                _ => None,
            };
            if let Some(target) = target {
                for span in [expr.span, parent] {
                    self.found_target(source, span, target);
                }
            }
            from = step.target;
        }
    }

    /// `?` in the body of a macro converts the error with `From` inside `core`. An impl for two types that name
    /// no workspace type is outside the workspace (the orphan rule). Any other conversion is not bound here.
    fn question(&mut self, source: DefId, expr: &Expr<'tcx>, types: &TypeckResults<'tcx>) {
        let data = expr.span.ctxt().outer_expn_data();
        if !matches!(
            data.kind,
            ExpnKind::Desugaring(DesugaringKind::QuestionMark)
        ) {
            return;
        }
        let ExprKind::Call(callee, _) = expr.kind else {
            return;
        };
        let ty::FnDef(def, args) = *types.expr_ty(callee).kind() else {
            return;
        };
        if !self.tcx.is_lang_item(def, LangItem::TryTraitFromResidual)
            || self.outside_call(expr.span).is_none()
        {
            return;
        }
        let Some(args) = args.no_bound_vars() else {
            return self.found(expr.span, Found::Unread);
        };
        // The residual of an `Option` holds no error.
        if args.types().any(|ty| {
            ty.ty_adt_def()
                .is_some_and(|adt| self.tcx.is_lang_item(adt.did(), LangItem::Option))
        }) {
            return;
        }
        let error = |ty: Ty<'tcx>| match ty.kind() {
            ty::Adt(_, args) => args.types().last().unwrap_or(ty),
            _ => ty,
        };
        let errors: Vec<_> = args.types().map(error).collect();
        if matches!(errors[..], [to, from] if to == from) {
            return;
        }
        let workspace = errors.iter().flat_map(|ty| ty.walk()).any(|part| {
            part.as_type()
                .and_then(|ty| ty.ty_adt_def())
                .is_some_and(|adt| crate::body::inside(self.state, self.tcx, adt.did()))
        });
        if workspace {
            if let Some((source, span)) = self.site_origin(source, expr.span) {
                self.unresolved(source, span, Cause::UnresolvedOperation);
            }
        }
    }

    pub(super) fn read_pattern(&mut self, pattern: &Pat<'tcx>) {
        self.found(pattern.span, Found::Language);
        if matches!(pattern.kind, PatKind::Binding(..)) {
            if let Some(types) = self.typeck(pattern.hir_id) {
                let ty = types.node_type_opt(pattern.hir_id);
                self.held(pattern.hir_id, pattern.span, ty);
            }
        }
    }

    pub(super) fn read_statement(&mut self, statement: &Stmt<'tcx>) {
        if let StmtKind::Semi(value) = statement.kind {
            if let Some(types) = self.typeck(value.hir_id) {
                let ty = types.expr_ty_opt(value);
                self.held(value.hir_id, statement.span, ty);
            }
        }
    }

    /// The macro holds a value and drops it at the end of its code. The drop has no expression.
    fn held(&mut self, at: rustc_hir::HirId, span: Span, ty: Option<Ty<'tcx>>) {
        let source = at.owner.def_id.to_def_id();
        if self.outside_call(span).is_some()
            && ty.is_some_and(|ty| self.drops(source, ty, &mut HashSet::new()))
        {
            self.found(span, Found::Unread);
        }
    }

    /// Whether a drop of the type can run a `Drop` impl of another workspace module.
    fn drops(&mut self, source: DefId, ty: Ty<'tcx>, seen: &mut HashSet<Ty<'tcx>>) -> bool {
        const LIMIT: usize = 256;
        if !seen.insert(ty) {
            return false;
        }
        if seen.len() > LIMIT {
            return true;
        }
        match *ty.kind() {
            ty::Adt(adt, args) => {
                let tcx = self.tcx;
                if adt.is_manually_drop() {
                    return false;
                }
                let own = tcx.adt_destructor(adt.did()).is_some()
                    && crate::body::inside(self.state, tcx, adt.did())
                    && module_of(tcx, adt.did()) != module_of(tcx, source);
                // `Vec<T>` holds a raw pointer: its type arguments name what it drops.
                own || args.types().any(|part| self.drops(source, part, seen))
                    || adt.all_fields().any(|field| {
                        let part = tcx.type_of(field.did).instantiate(tcx, args);
                        let env = ty::TypingEnv::post_analysis(tcx, source);
                        tcx.try_normalize_erasing_regions(env, part)
                            .map_or(true, |part| self.drops(source, part, seen))
                    })
            }
            ty::Tuple(parts) => parts.iter().any(|part| self.drops(source, part, seen)),
            ty::Array(part, _) | ty::Slice(part) => self.drops(source, part, seen),
            ty::Closure(_, args) => args
                .as_closure()
                .upvar_tys()
                .iter()
                .any(|part| self.drops(source, part, seen)),
            ty::Dynamic(..) => true,
            _ => false,
        }
    }
}

fn trait_object(ty: Ty<'_>) -> Option<DefId> {
    ty.walk()
        .filter_map(|part| part.as_type())
        .find_map(|part| match part.kind() {
            ty::Dynamic(traits, ..) => traits.principal_def_id(),
            _ => None,
        })
}
