// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Capture compiler-selected calls from a MIR body.

use crate::state::{Capture, GenericFn, Module, State};
use rustc_hir::def_id::{DefId, LocalDefId, LOCAL_CRATE};
use rustc_middle::mir::visit::Visitor;
use rustc_middle::mir::{Body, Location, Terminator, TerminatorKind};
use rustc_middle::ty::{self, TyCtxt};
use std::collections::BTreeSet;

struct Walk<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    st: &'a mut Capture,
    module: u32,
    root: DefId,
    body_def: DefId,
    calls: Vec<(rustc_span::Span, ty::Ty<'tcx>)>,
    macro_calls: crate::macro_calls::Origins,
}

fn type_params(tcx: TyCtxt<'_>, d: DefId) -> usize {
    let g = tcx.generics_of(d);
    g.own_counts().types
        + g.parent
            .map_or(0, |p| tcx.generics_of(p).own_counts().types)
}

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

impl<'tcx> Visitor<'tcx> for Walk<'_, 'tcx> {
    fn visit_terminator(&mut self, t: &Terminator<'tcx>, l: Location) {
        if let TerminatorKind::Call { func, fn_span, .. } = &t.kind {
            let fty = func.ty(&self.body.local_decls, self.tcx);
            let at = ((self.root, self.module), self.body_def);
            crate::selected::eq_site(self.st, self.tcx, at, fty, t.source_info.span);
            let origin = self.macro_calls.get(&fn_span.lo()).copied();
            let spans = (t.source_info.span, *fn_span, origin);
            crate::resolved::method_site(self.st, self.tcx, at, fty, spans, &self.calls);
        }
        self.super_terminator(t, l);
    }
}

/// Capture the calls of a body when rustc builds its MIR.
pub(crate) fn visit<'tcx>(st: &mut Capture, tcx: TyCtxt<'tcx>, d: LocalDefId, body: &Body<'tcx>) {
    let did = d.to_def_id();
    let (module, file) = crate::items::module(tcx, st, tcx.parent_module_from_def_id(d));
    st.modules.entry(module).or_insert_with(|| Module {
        file,
        mentions: BTreeSet::new(),
        dyns: BTreeSet::new(),
        opaques: BTreeSet::new(),
        dyn_in: BTreeSet::new(),
        erased: false,
    });
    let root = tcx.typeck_root_def_id(did);
    let me = st.names.def(tcx, root);
    let generic = type_params(tcx, root) > 0;
    let mut walk = Walk {
        tcx,
        body,
        st: &mut *st,
        module,
        root,
        body_def: did,
        macro_calls: crate::macro_calls::in_body(tcx, d, body),
        calls: body
            .basic_blocks
            .iter()
            .filter_map(|block| match &block.terminator().kind {
                TerminatorKind::Call { func, .. } => Some((
                    block.terminator().source_info.span,
                    func.ty(&body.local_decls, tcx),
                )),
                _ => None,
            })
            .collect(),
    };
    walk.visit_body(body);
    if generic && !st.fns.contains_key(&me) {
        let implements = tcx
            .opt_associated_item(root)
            .and_then(|i| i.trait_item_def_id())
            .map(|t| st.names.def(tcx, t));
        st.fns.insert(me, GenericFn { module, implements });
    }
}
