// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Compiler-selected method calls and unresolved call sites.

use crate::items::absolute;
use crate::state::{Capture, Resolved, State};
use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, GenericArgsRef, Ty, TyCtxt, TypeVisitableExt};
use rustc_span::{FileName, Span};

/// Resolve one call to a concrete function when the compiler can select it.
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

fn place(st: &mut State, tcx: TyCtxt<'_>, fn_span: Span) -> Option<(u32, u32, u32)> {
    let start = tcx.sess.source_map().lookup_char_pos(fn_span.lo());
    if !matches!(start.file.name, FileName::Real(_)) {
        return None;
    }
    let path = absolute(&start.file.name.prefer_local_unconditionally().to_string());
    let rel = path.strip_prefix(&st.root)?.to_string();
    let line = u32::try_from(start.line).unwrap_or(u32::MAX);
    Some((
        st.names.text(&rel),
        line,
        u32::try_from(start.col.0).unwrap_or(u32::MAX),
    ))
}

fn unresolved(st: &mut State, tcx: TyCtxt<'_>, caller: u32, fn_span: Span) {
    let Some((file, line, column)) = place(st, tcx, fn_span) else {
        return;
    };
    let callee = st.names.text("<unresolved>");
    st.calls.insert(Resolved {
        operand: None,
        from: caller,
        to: None,
        callee,
        file,
        callee_file: None,
        open: Some(st.names.text("<unresolved>")),
        line,
        column,
        macro_site: None,
    });
}

/// Record a compiler-selected method or an unresolved call site.
pub(crate) fn method_site<'tcx>(
    st: &mut Capture,
    tcx: TyCtxt<'tcx>,
    ((owner, caller), body): ((DefId, u32), DefId),
    func_ty: Ty<'tcx>,
    (span, fn_span, origin): (Span, Span, Option<Span>),
) {
    if fn_span.from_expansion() || fn_span.lo() == span.lo() {
        return;
    }
    let ty::FnDef(def, args) = *func_ty.kind() else {
        return;
    };
    let trait_of = tcx.trait_of_assoc(def);
    if trait_of.is_some() && trait_of == tcx.lang_items().eq_trait() {
        unresolved(st, tcx, caller, fn_span);
        return;
    }
    let args = tcx.erase_and_anonymize_regions(args);
    let resolved = st.query(|| {
        let env = ty::TypingEnv::post_analysis(tcx, owner);
        resolve(tcx, env, (def, args))
    });
    let Some((callee, _)) = resolved else {
        unresolved(st, tcx, caller, fn_span);
        return;
    };
    let Some((file, line, column)) = place(st, tcx, fn_span) else {
        return;
    };
    let macro_site = origin
        .and_then(|span| place(st, tcx, span))
        .filter(|(source, _, _)| *source == file)
        .map(|(_, line, column)| (line, column));
    let callee_id = st.names.def(tcx, callee);
    let inside = crate::body::inside(st, tcx, callee);
    let to = inside.then(|| {
        let module = crate::selected::module_of(tcx, callee);
        st.names.def(tcx, module)
    });
    let callee_file = inside.then(|| crate::items::file(tcx, st, callee));
    st.calls.insert(Resolved {
        operand: to
            .filter(|to| *to != caller)
            .and_then(|_| crate::publication::at(body, (def, callee), span)),
        from: caller,
        to,
        callee: callee_id,
        file,
        callee_file,
        open: None,
        line,
        column,
        macro_site,
    });
}
