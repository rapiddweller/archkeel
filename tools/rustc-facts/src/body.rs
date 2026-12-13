// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Classify the definitions that can supply written evidence.

use crate::state::State;
use rustc_hir::def_id::{DefId, LOCAL_CRATE};
use rustc_middle::ty::TyCtxt;

/// A definition belongs to a verified workspace member, not merely a crate of the same name.
pub(crate) fn inside(st: &mut State, tcx: TyCtxt<'_>, d: DefId) -> bool {
    if d.krate == LOCAL_CRATE {
        return true;
    }
    if let Some(known) = st.workspace_defs.get(&d) {
        return *known;
    }
    let id = tcx.stable_crate_id(d.krate).as_u64();
    let inside = std::path::Path::new(&format!("{}/{id:016x}", st.registry)).is_file();
    st.workspace_defs.insert(d, inside);
    inside
}

/// Derived code belongs to its type door (AD-2260 rule 2).
pub(crate) fn derived(tcx: TyCtxt<'_>, source: DefId) -> bool {
    tcx.impl_of_assoc(tcx.typeck_root_def_id(source))
        .is_some_and(|implementation| tcx.is_automatically_derived(implementation))
}
