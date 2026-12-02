// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Find project sites that hand callbacks to an outside or unresolved callee.

use rustc_hir::def::Res;
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_hir::intravisit::{self, Visitor};
use rustc_hir::{BindingMode, Expr, ExprKind, HirId, PatKind, QPath};
use rustc_middle::ty::adjustment::{Adjust, PointerCoercion};
use rustc_middle::ty::{self, Ty, TyCtxt};
use rustc_span::Span;
use std::collections::{HashMap, HashSet};

use crate::state::State;

struct Calls<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    state: &'a mut State,
    caller: LocalDefId,
    incoming: HashMap<LocalDefId, Vec<HirId>>,
    local_calls: HashMap<HirId, (LocalDefId, Vec<&'tcx Expr<'tcx>>)>,
    sinks: Vec<&'tcx Expr<'tcx>>,
    handovers: Vec<(DefId, Span)>,
    parameters: HashMap<HirId, (LocalDefId, usize)>,
}

pub(super) struct Sites {
    pub(super) erasures: Vec<(DefId, Span)>,
    pub(super) handovers: Vec<(DefId, Span)>,
}

fn has_dyn(ty: Ty<'_>) -> bool {
    ty.walk()
        .filter_map(|arg| arg.as_type())
        .any(|ty| matches!(ty.kind(), ty::Dynamic(..)))
}

fn erases<'tcx>(types: &ty::TypeckResults<'tcx>, expr: &Expr<'tcx>) -> bool {
    let mut from = types.expr_ty(expr);
    for adjust in types.expr_adjustments(expr) {
        if matches!(adjust.kind, Adjust::Pointer(PointerCoercion::Unsize))
            && has_dyn(adjust.target)
            && !has_dyn(from)
        {
            return true;
        }
        from = adjust.target;
    }
    false
}

pub(super) fn sites(tcx: TyCtxt<'_>, state: &mut State) -> Sites {
    let mut calls = Calls {
        tcx,
        state,
        caller: rustc_hir::def_id::CRATE_DEF_ID,
        incoming: HashMap::new(),
        local_calls: HashMap::new(),
        sinks: Vec::new(),
        handovers: Vec::new(),
        parameters: HashMap::new(),
    };
    for owner in tcx.hir_body_owners() {
        if !tcx.has_typeck_results(owner) || crate::body::derived(tcx, owner.to_def_id()) {
            continue;
        }
        calls.caller = owner;
        let body = tcx.hir_body_owned_by(owner);
        for (index, param) in body.params.iter().enumerate() {
            if let PatKind::Binding(BindingMode::NONE, id, _, None) = param.pat.kind {
                calls.parameters.insert(id, (owner, index));
            }
        }
        calls.visit_expr(body.value);
    }
    let erasures = calls
        .sinks
        .iter()
        .copied()
        .flat_map(|sink| calls.origins(sink))
        .collect();
    Sites {
        erasures,
        handovers: calls.handovers,
    }
}

fn callable<'tcx>(tcx: TyCtxt<'tcx>, owner: LocalDefId, ty: Ty<'tcx>) -> bool {
    let ty = ty.peel_refs();
    let ty = match *ty.kind() {
        ty::Alias(alias) if alias.is_opaque() => {
            let env = ty::TypingEnv::post_analysis(tcx, owner);
            tcx.try_normalize_erasing_regions(env, ty::Unnormalized::new(ty))
                .unwrap_or(ty)
        }
        _ => ty,
    };
    matches!(ty.peel_refs().kind(), ty::FnPtr(..) | ty::Closure(..))
}

impl<'tcx> Visitor<'tcx> for Calls<'_, 'tcx> {
    fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
        let tcx = self.tcx;
        let types = tcx.typeck(self.caller);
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
                    .type_dependent_def_id(expr.hir_id)
                    .map(|def| (def, types.node_args(expr.hir_id))),
                std::iter::once(receiver).chain(inputs).collect(),
            ),
            _ => {
                intravisit::walk_expr(self, expr);
                return;
            }
        };
        let dyn_inputs: Vec<_> = inputs
            .iter()
            .copied()
            .filter(|input| has_dyn(types.expr_ty_adjusted(input)))
            .collect();
        let hands_over = inputs
            .iter()
            .any(|input| callable(tcx, self.caller, types.expr_ty_adjusted(input)));
        if !hands_over && dyn_inputs.is_empty() && !has_dyn(types.expr_ty_adjusted(expr)) {
            intravisit::walk_expr(self, expr);
            return;
        }
        let target = callee.and_then(|(def, args)| {
            let env = ty::TypingEnv::post_analysis(tcx, self.caller);
            crate::resolved::resolve(tcx, env, (def, args)).map(|(def, _)| def)
        });
        if let Some(local) = target.and_then(DefId::as_local) {
            self.incoming.entry(local).or_default().push(expr.hir_id);
            self.local_calls.insert(expr.hir_id, (local, inputs));
        } else if target.is_none_or(|def| !crate::body::inside(self.state, tcx, def)) {
            self.sinks.extend(dyn_inputs);
            if hands_over {
                self.handovers
                    .push((self.caller.to_def_id(), expr.span.source_callsite()));
            }
        }
        intravisit::walk_expr(self, expr);
    }
}

impl<'tcx> Calls<'_, 'tcx> {
    fn origins(&self, sink: &'tcx Expr<'tcx>) -> Vec<(DefId, Span)> {
        let mut sites = Vec::new();
        let mut seen = HashSet::new();
        let mut pending = vec![(sink, Vec::new())];
        while let Some((expr, mut context)) = pending.pop() {
            if !seen.insert((expr.hir_id, context.clone())) {
                continue;
            }
            let owner = expr.hir_id.owner.def_id;
            let types = self.tcx.typeck(owner);
            if erases(types, expr) {
                sites.push((owner.to_def_id(), expr.span.source_callsite()));
                continue;
            }
            match expr.kind {
                ExprKind::Block(block, _) if block.stmts.is_empty() => {
                    if let Some(tail) = block.expr {
                        pending.push((tail, context));
                    }
                }
                ExprKind::Path(QPath::Resolved(_, path)) => {
                    if let Res::Local(id) = path.res {
                        if let Some((function, index)) = self.parameters.get(&id) {
                            let known = context.pop();
                            let callers = known.as_slice();
                            let callers = if known.is_some() {
                                callers
                            } else {
                                self.incoming.get(function).map_or(&[][..], Vec::as_slice)
                            };
                            for call in callers {
                                if let Some(arg) = self.local_calls[call].1.get(*index) {
                                    pending.push((*arg, context.clone()));
                                }
                            }
                        }
                    }
                }
                _ => {
                    if let Some((callee, _)) = self.local_calls.get(&expr.hir_id) {
                        if let Some(body) = self.tcx.hir_maybe_body_owned_by(*callee) {
                            if !context.contains(&expr.hir_id) {
                                context.push(expr.hir_id);
                                pending.push((body.value, context));
                            }
                        }
                    }
                }
            }
        }
        sites
    }
}
