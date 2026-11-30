// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written type path of an operand of a compiler-selected operation (AD-2080).

use std::cmp::Ordering;
use std::collections::HashMap;

use rustc_hir::def::{CtorOf, DefKind, Res};
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_hir::intravisit::{self, Visitor};
use rustc_hir::{BinOpKind, Expr, ExprKind, Node, Path, QPath, Ty, TyKind};
use rustc_middle::ty::{self, TyCtxt};
use rustc_span::{kw, Span};

use crate::state::State;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Operand {
    body: LocalDefId,
    span: Span,
    callee: DefId,
    written_callee: DefId,
}

impl Ord for Operand {
    fn cmp(&self, other: &Self) -> Ordering {
        let key = |value: &Self| {
            (
                value.body.local_def_index.as_u32(),
                value.span,
                value.callee.krate.as_u32(),
                value.callee.index.as_u32(),
                value.written_callee.krate.as_u32(),
                value.written_callee.index.as_u32(),
            )
        };
        key(self).cmp(&key(other))
    }
}

impl PartialOrd for Operand {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub(crate) fn at(
    body: DefId,
    (written_callee, callee): (DefId, DefId),
    span: Span,
) -> Option<Operand> {
    if span.from_expansion() {
        return None;
    }
    Some(Operand {
        body: body.as_local()?,
        span,
        callee,
        written_callee,
    })
}

#[derive(Default)]
struct Sites<'hir>(HashMap<Span, Option<&'hir Expr<'hir>>>);

impl<'hir> Visitor<'hir> for Sites<'hir> {
    fn visit_expr(&mut self, expr: &'hir Expr<'hir>) {
        if !expr.span.from_expansion()
            && matches!(expr.kind, ExprKind::Binary(..) | ExprKind::MethodCall(..))
        {
            self.0
                .entry(expr.span)
                .and_modify(|site| *site = None)
                .or_insert(Some(expr));
        }
        intravisit::walk_expr(self, expr);
    }
}

#[derive(Default)]
pub(crate) struct Bodies<'hir>(HashMap<LocalDefId, Sites<'hir>>);

impl<'hir> Bodies<'hir> {
    pub(crate) fn receipt(
        &mut self,
        tcx: TyCtxt<'hir>,
        st: &mut State,
        operand: Option<Operand>,
    ) -> Option<Vec<u32>> {
        let Operand {
            body,
            span,
            callee,
            written_callee,
        } = operand?;
        let hir_body = tcx.hir_maybe_body_owned_by(body)?;
        let sites = self.0.entry(body).or_insert_with(|| {
            let mut sites = Sites::default();
            sites.visit_body(hir_body);
            sites
        });
        let expr = (*sites.0.get(&span)?)?;
        if tcx.typeck(body).type_dependent_def_id(expr.hir_id) != Some(written_callee) {
            return None;
        }
        let imp = tcx
            .trait_impl_of_assoc(callee)
            .or_else(|| tcx.inherent_impl_of_assoc(callee))?;
        let self_ty = tcx.type_of(imp).instantiate_identity().skip_norm_wip();
        let ty::Adt(adt, _) = self_ty.kind() else {
            return None;
        };
        let nominal = adt.did();
        let at = |expr| operand_path(tcx, body, expr, nominal);
        let path = match expr.kind {
            ExprKind::MethodCall(_, receiver, ..) => at(receiver)?,
            ExprKind::Binary(op, lhs, rhs) if op.node == BinOpKind::Eq => {
                match (at(lhs), at(rhs)) {
                    (Some(left), Some(right)) if left == right => left,
                    (Some(path), None) if local_field(rhs) => path,
                    (None, Some(path)) if local_field(lhs) => path,
                    _ => return None,
                }
            }
            _ => return None,
        };
        let module = crate::selected::module_of(tcx, nominal);
        let mut ids = vec![
            st.names.def(tcx, module),
            st.names.text(tcx.item_name(nominal).as_str()),
            crate::items::file(tcx, st, nominal),
        ];
        ids.extend(path.iter().map(|name| st.names.text(name)));
        Some(ids)
    }
}

fn local_field(expr: &Expr<'_>) -> bool {
    !expr.span.from_expansion()
        && matches!(expr.kind, ExprKind::Field(base, _) if !base.span.from_expansion() && matches!(
            base.kind, ExprKind::Path(QPath::Resolved(None, path)) if matches!(path.res, Res::Local(_))
        ))
}

fn operand_path(
    tcx: TyCtxt<'_>,
    body: LocalDefId,
    expr: &Expr<'_>,
    nominal: DefId,
) -> Option<Vec<String>> {
    if expr.span.from_expansion() {
        return None;
    }
    let ExprKind::Path(QPath::Resolved(None, path)) = expr.kind else {
        return None;
    };
    let path = match path.res {
        Res::Local(binding) => {
            let mut ty = match tcx.parent_hir_node(binding) {
                Node::LetStmt(local) => local.ty?,
                Node::Param(param) => {
                    let hir_body = tcx.hir_body_owned_by(body);
                    let at = hir_body
                        .params
                        .iter()
                        .position(|p| p.hir_id == param.hir_id)?;
                    let decl = tcx.hir_fn_decl_by_hir_id(tcx.hir_body_owner(hir_body.id()))?;
                    decl.inputs.get(at)?
                }
                _ => return None,
            };
            while let TyKind::Ref(_, inner) = ty.kind {
                ty = inner.ty;
            }
            written_ty(ty)?
        }
        _ => path,
    };
    nominal_path(tcx, path, nominal)
}

fn written_ty<'hir>(ty: &'hir Ty<'hir>) -> Option<&'hir Path<'hir>> {
    match ty.kind {
        TyKind::Path(QPath::Resolved(None, path)) if !ty.span.from_expansion() => Some(path),
        _ => None,
    }
}

fn nominal_path(tcx: TyCtxt<'_>, path: &Path<'_>, nominal: DefId) -> Option<Vec<String>> {
    let mut names = Vec::new();
    for segment in path.segments {
        let ident = segment.ident;
        if ident.name == kw::PathRoot || ident.span.from_expansion() {
            return None;
        }
        names.push(ident.as_str().to_owned());
        match segment.res {
            Res::Def(DefKind::Enum | DefKind::Struct | DefKind::Union, id) if id == nominal => {
                return Some(names);
            }
            Res::Def(DefKind::Ctor(CtorOf::Struct, _), id) if tcx.parent(id) == nominal => {
                return Some(names);
            }
            _ => {}
        }
    }
    None
}
