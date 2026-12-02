// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind generic callback sites to the instances that rustc compiled.

use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_hir::{Expr, ExprKind, HirId};
use rustc_middle::mono::MonoItem;
use rustc_middle::ty::{self, TyCtxt};
use rustc_span::Span;
use std::collections::{HashMap, HashSet};

use super::Written;

pub(super) type Instances<'tcx> = HashMap<LocalDefId, Vec<ty::Instance<'tcx>>>;

fn instances(tcx: TyCtxt<'_>) -> Instances<'_> {
    let mut found = Instances::new();
    let mut seen = HashSet::new();
    for unit in tcx.collect_and_partition_mono_items(()).codegen_units {
        for item in unit.items().keys() {
            let MonoItem::Fn(instance) = *item else {
                continue;
            };
            if let ty::InstanceKind::Item(def) = instance.def {
                if let Some(local) = def.as_local() {
                    if seen.insert(instance) {
                        found.entry(local).or_default().push(instance);
                    }
                }
            }
        }
    }
    found
}

impl<'tcx> Written<'_, 'tcx> {
    pub(super) fn linked_callback(&mut self, expr: &'tcx Expr<'tcx>) {
        let ExprKind::Call(callee, _) = expr.kind else {
            return;
        };
        let span = expr.span;
        let at = expr.hir_id;
        let source = at.owner.def_id.to_def_id();
        if span.from_expansion() || crate::body::derived(self.tcx, source) {
            return;
        }
        let Some(types) = self.typeck(at) else {
            return;
        };
        let operand = types.expr_ty(callee);
        if !matches!(operand.peel_refs().kind(), ty::Param(_) | ty::Alias(..))
            || types.type_dependent_def_id(at).is_none()
        {
            return;
        }
        self.callback_instances(source, span, at, operand);
    }

    fn callback_instances(&mut self, source: DefId, span: Span, at: HirId, operand: ty::Ty<'tcx>) {
        let tcx = self.tcx;
        let Some(body) = super::ops::body_owner(tcx, at) else {
            return;
        };
        let env = ty::TypingEnv::fully_monomorphized();
        let index = self
            .callback_instances
            .get_or_insert_with(|| instances(tcx));
        let targets: Vec<_> = index
            .get(&body)
            .into_iter()
            .flatten()
            .map(|instance| {
                instance
                    .try_instantiate_mir_and_normalize_erasing_regions(
                        tcx,
                        env,
                        ty::EarlyBinder::bind(operand),
                    )
                    .ok()
            })
            .collect();
        let mut open = targets.is_empty();
        for target in targets {
            match target.map(|ty| *ty.peel_refs().kind()) {
                Some(ty::FnDef(def, args)) => self.instance(source, span, at, def, args, true),
                Some(ty::Closure(def, _)) => {
                    self.namespace(source, span, crate::selected::module_of(tcx, def));
                }
                _ => open = true,
            }
        }
        if open {
            self.unresolved(source, span, super::Cause::GenericOrVirtual);
        }
    }
}
