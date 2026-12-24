// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Resolve the callable and implementation of an authored operation.

use rustc_hir::def::{CtorKind, CtorOf, DefKind, Res};
use rustc_hir::def_id::DefId;
use rustc_hir::def_id::LocalDefId;
use rustc_hir::{Expr, ExprKind, HirId, Node, QPath, TyKind};
use rustc_middle::traits::ImplSource;
use rustc_middle::ty::{self, TyCtxt, TypeVisitableExt};

use super::Written;

pub(super) fn bound<'tcx>(
    tcx: TyCtxt<'tcx>,
    def: DefId,
    args: ty::GenericArgsRef<'tcx>,
) -> Option<DefId> {
    let trait_id = tcx.trait_of_assoc(def)?;
    if args.has_infer() {
        return None;
    }
    // The written trait is the door. A hidden or later chosen implementation belongs to another door (AD-2260 rule 2):
    // the factory for `impl Trait`, the instantiating caller for a type parameter. A `dyn` choice is a window of lane J.
    match args.types().next()?.peel_refs().kind() {
        ty::Param(_) | ty::Dynamic(..) => Some(trait_id),
        ty::Alias(_, alias)
            if alias.is_opaque() || matches!(alias.kind, ty::AliasTyKind::Projection { .. }) =>
        {
            Some(trait_id)
        }
        _ => None,
    }
}

pub(super) fn selected<'tcx>(
    tcx: TyCtxt<'tcx>,
    env: ty::TypingEnv<'tcx>,
    def: DefId,
    args: ty::GenericArgsRef<'tcx>,
) -> Option<(DefId, Option<(DefId, ty::Ty<'tcx>)>)> {
    let args = tcx.erase_and_anonymize_regions(args);
    if let Some(trait_id) = tcx.trait_of_assoc(def) {
        let (callee, _) = crate::resolved::resolve(tcx, env, (def, args))?;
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
    pub(super) fn bound_operation(
        &mut self,
        source: DefId,
        span: rustc_span::Span,
        at: rustc_hir::HirId,
        def: DefId,
        args: ty::GenericArgsRef<'tcx>,
        nominal: bool,
    ) -> bool {
        if let Some(owner) = bound(self.tcx, def, args) {
            let facade = self.operation_facade(at);
            self.operation(source, span, def, Some(owner), None, (nominal, facade));
            true
        } else {
            self.instance(source, span, at, def, args, nominal);
            false
        }
    }

    pub(super) fn expression(&mut self, expr: &'tcx Expr<'tcx>) {
        let at = expr.hir_id;
        let Some(types) = self.typeck(at) else {
            // An item with no body of its own (a struct, an alias) holds only anonymous constants such as
            // `[T; 3]` or `= 1`; the compiler types them apart from this owner.
            if self.tcx.hir_maybe_body_owned_by(at.owner.def_id).is_none() {
                return;
            }
            // A silent skip would let the rules over this module PASS without evidence (AD-2260 rule 12).
            // The body span is equal for every expression of the body, so the reader keeps one row.
            self.unresolved(
                at.owner.def_id.to_def_id(),
                self.tcx.def_span(at.owner.def_id),
                super::Cause::NoTypeck,
            );
            return;
        };
        let source = at.owner.def_id.to_def_id();
        // A derive writes this code. It belongs to the door of the type (AD-2260 rule 2), not to an author.
        if self.derived(source, expr.span) {
            return;
        }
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
        let Some((source, span)) = self.site_origin(source, span) else {
            return;
        };
        match expr.kind {
            ExprKind::Field(base, _) => {
                if let ty::Adt(adt, _) = types.expr_ty_adjusted(base).peel_refs().kind() {
                    let index = types.field_index(at);
                    let field = adt.non_enum_variant().fields[index].did;
                    self.operation(source, span, field, Some(adt.did()), None, (true, None));
                }
            }
            ExprKind::Call(callee, _) => {
                let local = match callee.kind {
                    ExprKind::Path(ref path) => match types.qpath_res(path, callee.hir_id) {
                        Res::Def(..) => return,
                        Res::Local(_) => true,
                        _ => false,
                    },
                    // The field operation has its own door. Require a local receiver and a
                    // field of this module, with no user-defined dereference in between.
                    ExprKind::Field(base, _) if !base.span.from_expansion() => {
                        matches!(base.kind, ExprKind::Path(ref path)
                            if matches!(types.qpath_res(path, base.hir_id), Res::Local(_)))
                            && matches!(types.expr_ty(base).peel_refs().kind(), ty::Adt(adt, _)
                                if !adt.is_enum() && adt.did().is_local()
                                && types.expr_ty_adjusted(base).peel_refs() == types.expr_ty(base).peel_refs()
                                && super::module_of(self.tcx, adt.did()) == super::module_of(self.tcx, source))
                    }
                    _ => false,
                };
                // A reference to a callable is called through it, so the written type is the one behind the reference.
                match *types.expr_ty(callee).peel_refs().kind() {
                    ty::FnDef(def, args) => match args.no_bound_vars() {
                        Some(args) => {
                            self.bound_operation(source, span, at, def, args, true);
                        }
                        None => self.unresolved(source, span, super::Cause::GenericOrVirtual),
                    },
                    // A bound trait does not identify the callback that a concrete caller supplies.
                    kind @ (ty::Param(_) | ty::Alias(..)) => {
                        let Some(def) = types.type_dependent_def_id(at) else {
                            self.unresolved(source, span, super::Cause::UnresolvedOperation);
                            return;
                        };
                        let bound =
                            self.bound_operation(source, span, at, def, types.node_args(at), true);
                        // A local parameter names no provider. The visitor checks the arguments separately.
                        let cause = if bound
                            && local
                            && matches!(kind, ty::Param(_))
                            && !expr.span.from_expansion()
                            && !callee.span.from_expansion()
                        {
                            let signature = self
                                .tcx
                                .fn_sig(def)
                                .instantiate(self.tcx, types.node_args(at));
                            let env = ty::TypingEnv::post_analysis(self.tcx, source);
                            match self.tcx.try_normalize_erasing_regions(env, signature) {
                                Ok(signature) => super::Cause::BoundCallback {
                                    field: matches!(callee.kind, ExprKind::Field(..)),
                                    signature: format!(
                                        "{} {}",
                                        crate::names::path(self.tcx, def),
                                        crate::names::type_path(signature)
                                    ),
                                },
                                Err(_) => super::Cause::GenericOrVirtual,
                            }
                        } else {
                            super::Cause::GenericOrVirtual
                        };
                        self.unresolved(source, span, cause);
                    }
                    // The run time chooses the callee: a window. The collector drops this row only where the MIR
                    // inventory holds a window at the same site.
                    ty::FnPtr(..) | ty::Dynamic(..) => {
                        self.unresolved(source, span, super::Cause::ClosureCall)
                    }
                    // A closure written in this body is visited where it is written.
                    ty::Closure(..) => {}
                    _ => self.unresolved(source, span, super::Cause::UnresolvedOperation),
                }
            }
            _ => match types.type_dependent_def_id(at) {
                Some(def) => {
                    self.bound_operation(source, span, at, def, types.node_args(at), true);
                }
                None if matches!(expr.kind, ExprKind::MethodCall(..)) => {
                    self.unresolved(source, span, super::Cause::UnresolvedOperation)
                }
                None => {}
            },
        }
    }
}

/// The body that types the node: a function, a constant or an anonymous constant such as an array length.
pub(super) fn body_owner(tcx: TyCtxt<'_>, at: HirId) -> Option<LocalDefId> {
    std::iter::once(tcx.hir_node(at))
        .chain(tcx.hir_parent_iter(at).map(|(_, node)| node))
        .find_map(|node| node.associated_body().map(|(owner, _)| owner))
}

impl<'tcx> Written<'_, 'tcx> {
    /// `selected` names no impl: a type parameter is open, or the impl is built in (a tuple `clone`), or the
    /// cause is not proven (`Visitor::visit_*` on a workspace type). A trait call then names the trait item: the trait is the door, and a
    /// workspace type that is the receiver is a second door. The impl belongs to the door of the code that
    /// picks the type (AD-2260 rule 2); its own component is not checked here (decided by the lead).
    fn trait_door(
        &mut self,
        source: DefId,
        span: rustc_span::Span,
        def: DefId,
        args: ty::GenericArgsRef<'tcx>,
        nominal: bool,
    ) -> bool {
        let Some(trait_id) = self.tcx.trait_of_assoc(def) else {
            return false;
        };
        self.operation(source, span, def, Some(trait_id), None, (nominal, None));
        if let Some(&ty::Adt(adt, _)) = args.types().next().map(|ty| ty.peel_refs().kind()) {
            self.operation(source, span, def, Some(adt.did()), None, (nominal, None));
        }
        true
    }

    fn instance(
        &mut self,
        source: DefId,
        span: rustc_span::Span,
        at: HirId,
        def: DefId,
        args: ty::GenericArgsRef<'tcx>,
        nominal: bool,
    ) {
        let tcx = self.tcx;
        let facade = self.operation_facade(at);
        let env = ty::TypingEnv::post_analysis(tcx, at.owner.def_id);
        let Some((callee, implementation)) = selected(tcx, env, def, args) else {
            if !args.has_infer() && self.trait_door(source, span, def, args, nominal) {
                return;
            }
            let cause = if args.has_param() || args.has_infer() {
                super::Cause::GenericOrVirtual
            } else {
                super::Cause::UnresolvedOperation
            };
            self.unresolved(source, span, cause);
            return;
        };
        if let Some((implementation, self_ty)) = implementation {
            match *self_ty.peel_refs().kind() {
                ty::Adt(adt, _) => self.operation(
                    source,
                    span,
                    callee,
                    Some(adt.did()),
                    Some(implementation),
                    (
                        nominal,
                        facade.or_else(|| {
                            tcx.inherent_impl_of_assoc(callee)?;
                            self.inherent_facade(at, adt.did())
                        }),
                    ),
                ),
                ty::Bool
                | ty::Char
                | ty::Int(_)
                | ty::Uint(_)
                | ty::Float(_)
                | ty::Str
                | ty::Slice(_)
                | ty::Array(..)
                | ty::Tuple(_)
                | ty::RawPtr(..)
                | ty::Ref(..)
                | ty::Dynamic(..)
                | ty::Param(_) => self.operation(
                    source,
                    span,
                    callee,
                    None,
                    Some(implementation),
                    (false, facade),
                ),
                _ => self.unresolved(source, span, super::Cause::UnresolvedOperation),
            }
        } else if tcx.def_kind(callee) == DefKind::Fn {
            self.operation(source, span, callee, Some(callee), None, (nominal, facade));
        } else if let (DefKind::Ctor(..), &ty::Adt(adt, _)) = (
            tcx.def_kind(callee),
            tcx.fn_sig(callee)
                .skip_binder()
                .output()
                .skip_binder()
                .kind(),
        ) {
            // `Self(..)` builds the type: the type is the door.
            self.operation(
                source,
                span,
                callee,
                Some(adt.did()),
                None,
                (nominal, facade),
            );
        } else {
            self.unresolved(source, span, super::Cause::UnresolvedOperation);
        }
    }

    pub(super) fn typeck(&self, at: HirId) -> Option<&'tcx ty::TypeckResults<'tcx>> {
        let owner = body_owner(self.tcx, at)?;
        self.tcx
            .has_typeck_results(owner)
            .then(|| self.tcx.typeck(owner))
    }

    /// An associated type written as a path (`T::Item`) names the item of its trait: that trait is the door.
    pub(super) fn type_path(&mut self, ty: &'tcx rustc_hir::Ty<'tcx>) {
        let TyKind::Path(QPath::TypeRelative(_, segment)) = ty.kind else {
            return;
        };
        let owner = ty.hir_id.owner.def_id.to_def_id();
        let Some((source, span)) = self.site_origin(owner, segment.ident.span) else {
            return;
        };
        // `lower_ty` can fail inside a body: the type that its typeck recorded is the compiler fact there.
        // The walk stops at an item: the signature of an item nested in a body is lowered like any signature.
        let in_body = self
            .tcx
            .hir_parent_iter(ty.hir_id)
            .take_while(|(_, node)| {
                !matches!(
                    node,
                    Node::Item(_) | Node::ImplItem(_) | Node::TraitItem(_) | Node::ForeignItem(_)
                )
            })
            .any(|(_, node)| {
                matches!(
                    node,
                    Node::Expr(_)
                        | Node::Stmt(_)
                        | Node::LetStmt(_)
                        | Node::Block(_)
                        | Node::Arm(_)
                        | Node::Pat(_)
                        | Node::AnonConst(_)
                        | Node::ConstBlock(_)
                )
            });
        let lowered = if in_body {
            self.typeck(ty.hir_id)
                .and_then(|types| types.node_type_opt(ty.hir_id))
        } else {
            Some(rustc_hir_analysis::lower_ty(self.tcx, ty))
        };
        let Some(lowered) = lowered else {
            self.unresolved(source, span, super::Cause::UnresolvedBinding);
            return;
        };
        match lowered.kind() {
            ty::Alias(
                _,
                ty::AliasTy {
                    kind: ty::AliasTyKind::Projection { def_id },
                    ..
                },
            ) => {
                let item = *def_id;
                let owner = self.tcx.parent(item);
                self.operation(source, span, item, Some(owner), None, (true, None));
            }
            ty::Error(_) => self.unresolved(source, span, super::Cause::UnresolvedBinding),
            // A type that the compiler already normalized is bound by the paths that name it.
            _ => {}
        }
    }

    fn inherent_facade(&self, at: HirId, owner: DefId) -> Option<DefId> {
        let Node::Expr(expr) = self.tcx.hir_node(at) else {
            return None;
        };
        if expr.span.from_expansion() {
            return None;
        }
        let ty = match expr.kind {
            ExprKind::Path(QPath::TypeRelative(base, _)) => base,
            ExprKind::MethodCall(_, receiver, ..) => self.parameter_type(at, receiver)?,
            _ => return None,
        };
        let TyKind::Path(QPath::Resolved(None, written)) = ty.kind else {
            return None;
        };
        // A deref target or a trait implementation can belong to a different owner.
        if written.span.from_expansion() || !matches!(written.res, Res::Def(_, id) if id == owner) {
            return None;
        }
        self.written_type_route(at.owner.def_id.to_def_id(), ty, owner)
            .map(|(module, _)| module)
    }

    fn parameter_type(
        &self,
        at: HirId,
        receiver: &Expr<'tcx>,
    ) -> Option<&'tcx rustc_hir::Ty<'tcx>> {
        let ExprKind::Path(QPath::Resolved(None, path)) = receiver.kind else {
            return None;
        };
        let Res::Local(binding) = path.res else {
            return None;
        };
        if path.span.from_expansion() {
            return None;
        }
        let function = at.owner.def_id;
        let body = self.tcx.hir_maybe_body_owned_by(function)?;
        let index = body.params.iter().position(|p| p.pat.hir_id == binding)?;
        let signature = self.tcx.hir_node_by_def_id(function).fn_decl()?;
        Some(signature.inputs.get(index)?.peel_refs())
    }

    fn operation_facade(&self, at: HirId) -> Option<DefId> {
        let Node::Expr(operation) = self.tcx.hir_node(at) else {
            return None;
        };
        let receiver = match operation.kind {
            ExprKind::MethodCall(_, receiver, ..) => receiver,
            // The left operand of an overloaded operator is the receiver of its selected method.
            ExprKind::Binary(_, receiver, _) if !operation.span.from_expansion() => receiver,
            _ => return None,
        };
        // A factory call `make()` or a unit struct value `Y` names the type that it hands on.
        let (factory, written) = match receiver.kind {
            ExprKind::Call(factory, _) => (factory, DefKind::Fn),
            ExprKind::Path(_) => (receiver, DefKind::Ctor(CtorOf::Struct, CtorKind::Const)),
            _ => return None,
        };
        let ExprKind::Path(QPath::Resolved(None, path)) = factory.kind else {
            return None;
        };
        if !matches!(path.res, Res::Def(kind, _) if kind == written) {
            return None;
        }
        // A single name (`Alias == Alias`) has its route in the `use` that binds it (AD-2260 rule 1).
        if let [name] = path.segments {
            let Res::Def(_, ctor) = path.res else {
                return None;
            };
            let source = self.tcx.hir_enclosing_body_owner(at).to_def_id();
            let owner = self.tcx.parent(ctor);
            return self
                .enum_route(source, name.ident.name, owner)
                .map(|(module, _)| module);
        }
        // The resolved prefix of this written call proves the route. An alias elsewhere does not.
        let [.., provider, _] = path.segments else {
            return None;
        };
        if provider.ident.span.from_expansion() {
            return None;
        }
        match provider.res {
            Res::Def(DefKind::Mod, module) => Some(module),
            _ => None,
        }
    }
}
