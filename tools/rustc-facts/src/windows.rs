// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Indirect call sites of one codegen unit's compiler session (AD-2260).

use rustc_hir::def::DefKind;
use rustc_hir::def_id::DefId;
use rustc_middle::mir::TerminatorKind;
use rustc_middle::ty::{self, Ty, TyCtxt};
use rustc_span::{FileName, Span};
use std::collections::BTreeSet;

use crate::{
    body, items,
    names::{self, Names},
    state::State,
    written::{module_of, Handover},
};

enum Call<'tcx> {
    Direct,
    Virtual {
        receiver: Ty<'tcx>,
        method: DefId,
        args: ty::GenericArgsRef<'tcx>,
    },
    Pointer(Ty<'tcx>),
    Unread,
}

/// Classify a call before monomorphization. A trait method whose `Self` is `dyn Trait` is a vtable call, and
/// `dyn Fn*` is one of them. A generic `T: Trait` call is a door: the written bound names it.
fn classify<'tcx>(tcx: TyCtxt<'tcx>, operand: Ty<'tcx>) -> Call<'tcx> {
    match *operand.kind() {
        ty::FnPtr(..) => Call::Pointer(operand),
        ty::FnDef(def, args) if tcx.trait_of_assoc(def).is_some() => {
            let Some(args) = args.no_bound_vars() else {
                return Call::Unread;
            };
            match args.first().and_then(|arg| arg.as_type()) {
                Some(receiver) if matches!(receiver.kind(), ty::Dynamic(..)) => Call::Virtual {
                    receiver,
                    method: def,
                    args,
                },
                _ => Call::Direct,
            }
        }
        ty::FnDef(..) => Call::Direct,
        _ => Call::Unread,
    }
}

fn site(tcx: TyCtxt<'_>, root: &str, span: Span, names: &mut Names) -> Option<String> {
    if span.is_dummy() {
        return None;
    }
    let map = tcx.sess.source_map();
    let start = map.lookup_char_pos(span.lo());
    let end = map.lookup_char_pos(span.hi());
    if start.file.name != end.file.name || !matches!(start.file.name, FileName::Real(_)) {
        return None;
    }
    let path = start.file.name.prefer_local_unconditionally().to_string();
    let file = names.text(&items::relative(root, &path));
    Some(format!(
        "\"file\":{file},\"line\":{},\"col\":{},\"end_line\":{},\"end_col\":{}",
        start.line, start.col.0, end.line, end.col.0,
    ))
}

/// The rows of one unit. `written` tells whether the unit also writes the written inventory: the row states it,
/// so a reader can bind the written coverage to this unit (a unit with no binding has no `door_bindings` row).
pub(crate) fn read(
    tcx: TyCtxt<'_>,
    st: &mut State,
    handovers: Vec<Handover>,
    written: bool,
) -> Vec<String> {
    let mut sites = BTreeSet::new();
    let mut complete = true;
    // Every local body, instantiated or not: an unused generic function still holds its call sites.
    for owner in tcx.hir_body_owners() {
        if matches!(
            tcx.def_kind(owner),
            DefKind::Fn | DefKind::AssocFn | DefKind::Closure
        ) {
            complete &= add_body(tcx, st, owner.to_def_id(), &mut sites);
        }
    }
    for (owner, span, callbacks) in handovers {
        let callbacks = callbacks
            .iter()
            .map(|(index, ty)| format!("[{index},{}]", st.names.text(ty)))
            .collect::<Vec<_>>()
            .join(",");
        complete &= add_site(
            tcx,
            st,
            owner,
            span,
            ("callback_handover", format!(",\"callbacks\":[{callbacks}]")),
            &mut sites,
        );
    }
    let mut rows = vec![format!(
        "{{\"k\":\"indirect_inventory\",\"complete\":{complete},\"written\":{written}}}"
    )];
    rows.extend(sites);
    rows
}

fn add_body(
    tcx: TyCtxt<'_>,
    st: &mut State,
    body_def: DefId,
    sites: &mut BTreeSet<String>,
) -> bool {
    let mir = tcx.optimized_mir(body_def);
    let mut complete = true;
    for block in mir.basic_blocks.iter() {
        let term = block.terminator();
        let (func, span) = match &term.kind {
            TerminatorKind::Call { func, fn_span, .. } => (func, *fn_span),
            TerminatorKind::TailCall { func, .. } => (func, term.source_info.span),
            _ => continue,
        };
        let operation = match classify(tcx, func.ty(mir, tcx)) {
            Call::Direct => continue,
            Call::Unread => {
                complete = false;
                continue;
            }
            Call::Virtual {
                receiver,
                method,
                args,
            } => {
                let receiver = st.names.text(&names::type_path(receiver));
                let signature = tcx.fn_sig(method).instantiate(tcx, args);
                let env = ty::TypingEnv::post_analysis(tcx, body_def);
                let Ok(signature) = tcx.try_normalize_erasing_regions(env, signature) else {
                    complete = false;
                    continue;
                };
                let signature = st.names.text(&names::type_path(signature));
                let method = st.names.text(&names::path(tcx, method));
                (
                    "virtual",
                    format!(
                        ",\"receiver\":{receiver},\"method\":{method},\"signature\":{signature}"
                    ),
                )
            }
            Call::Pointer(pointer) => {
                let signature = st.names.text(&names::type_path(pointer));
                ("fn_pointer", format!(",\"signature\":{signature}"))
            }
        };
        let origin = term
            .source_info
            .scope
            .inlined_instance(&mir.source_scopes)
            .map(|inlined| inlined.def_id())
            .filter(|&def| body::inside(st, tcx, def))
            .unwrap_or(body_def);
        complete &= add_site(tcx, st, origin, span, operation, sites);
    }
    complete
}

fn add_site(
    tcx: TyCtxt<'_>,
    st: &mut State,
    origin: DefId,
    span: Span,
    (kind, operation): (&str, String),
    sites: &mut BTreeSet<String>,
) -> bool {
    let expression = tcx.sess.source_map().span_to_snippet(span).ok();
    let expression = expression
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let Some(span) = site(tcx, &st.root, span, &mut st.names) else {
        return false;
    };
    let module = st.names.def(tcx, module_of(tcx, origin));
    let mut enclosing = origin;
    while tcx.def_kind(enclosing) == DefKind::Closure {
        let Some(parent) = tcx.opt_parent(enclosing) else {
            return false;
        };
        enclosing = parent;
    }
    let item = st.names.text(&tcx.def_path_str(enclosing));
    let owner_file = match origin.as_local() {
        Some(local) => {
            let (hir, _) = tcx.hir_get_module(tcx.parent_module_from_def_id(local));
            items::span_file(tcx, st, hir.spans.inner_span.source_callsite())
        }
        None => items::file(tcx, st, origin),
    };
    let kind = st.names.text(kind);
    let expression =
        expression.map_or_else(|| "null".to_owned(), |text| st.names.text(text).to_string());
    sites.insert(format!(
        "{{\"k\":\"indirect_call\",\"module\":{module},\"item\":{item},\"owner_file\":{owner_file},{span},\"kind\":{kind},\"expression\":{expression}{operation}}}"
    ));
    true
}
