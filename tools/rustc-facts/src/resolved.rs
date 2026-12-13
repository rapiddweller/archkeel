// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind a written operation to the compiler's concrete item.

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, GenericArgsRef, TyCtxt, TypeVisitableExt};

pub(crate) fn resolve<'tcx>(
    tcx: TyCtxt<'tcx>,
    env: ty::TypingEnv<'tcx>,
    (def, args): (DefId, GenericArgsRef<'tcx>),
) -> Option<(DefId, GenericArgsRef<'tcx>)> {
    if tcx.trait_of_assoc(def).is_none() {
        return Some((def, args));
    }
    if args.has_param() || args.has_infer() {
        return None;
    }
    let Ok(Some(instance)) = ty::Instance::try_resolve(tcx, env, def, args) else {
        return None;
    };
    let ty::InstanceKind::Item(selected) = instance.def else {
        return None;
    };
    (!instance.args.has_param()).then_some((selected, instance.args))
}
