// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Recognize erased pointer types in compiler call facts.

use rustc_middle::ty::{Ty, TyCtxt, TyKind};

pub(crate) fn erases(tcx: TyCtxt<'_>, pointee: Ty<'_>) -> bool {
    match pointee.kind() {
        TyKind::Tuple(items) => items.is_empty(),
        TyKind::Foreign(_) | TyKind::Int(_) | TyKind::Uint(_) => true,
        TyKind::Adt(..) => pointee.is_c_void(tcx),
        _ => false,
    }
}
