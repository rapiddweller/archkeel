// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Indirect call sites of one codegen unit's compiler session (AD-2260).

use rustc_middle::mir::TerminatorKind;
use rustc_middle::mono::MonoItem;
use rustc_middle::ty::{self, EarlyBinder, Instance, InstanceKind, Ty, TyCtxt, TypingEnv};
use rustc_span::{FileName, Span};
use std::collections::{BTreeSet, HashSet};

use crate::{body, items, names::Names, selected::module_of, state::State};

enum Call {
    Direct,
    Virtual,
    Pointer,
    Unread,
}

fn classify<'tcx>(tcx: TyCtxt<'tcx>, operand: Ty<'tcx>) -> Call {
    match *operand.kind() {
        ty::FnPtr(..) => Call::Pointer,
        ty::FnDef(def, args) => {
            match Instance::try_resolve(tcx, TypingEnv::fully_monomorphized(), def, args) {
                Ok(Some(instance)) if matches!(instance.def, InstanceKind::Virtual(..)) => {
                    Call::Virtual
                }
                Ok(Some(_)) => Call::Direct,
                _ => Call::Unread,
            }
        }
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

pub(crate) fn read(tcx: TyCtxt<'_>, st: &mut State) -> Vec<String> {
    let mut instances = HashSet::new();
    let mut sites = BTreeSet::new();
    let mut complete = true;
    let parts = tcx.collect_and_partition_mono_items(());
    for item in parts
        .codegen_units
        .iter()
        .flat_map(|unit| unit.items().keys())
    {
        let MonoItem::Fn(instance) = *item else {
            continue;
        };
        if instances.insert(instance) && body::inside(st, tcx, instance.def_id()) {
            complete &= add_instance(tcx, st, instance, &mut sites);
        }
    }
    let mut rows = vec![format!(
        "{{\"k\":\"indirect_inventory\",\"complete\":{complete}}}"
    )];
    rows.extend(sites);
    rows
}

fn add_instance<'tcx>(
    tcx: TyCtxt<'tcx>,
    st: &mut State,
    instance: Instance<'tcx>,
    sites: &mut BTreeSet<String>,
) -> bool {
    let mir = tcx.instance_mir(instance.def);
    let mut complete = true;
    for block in mir.basic_blocks.iter() {
        let term = block.terminator();
        let (func, span) = match &term.kind {
            TerminatorKind::Call { func, fn_span, .. } => (func, *fn_span),
            TerminatorKind::TailCall { func, .. } => (func, term.source_info.span),
            _ => continue,
        };
        let ty = instance.instantiate_mir_and_normalize_erasing_regions(
            tcx,
            TypingEnv::fully_monomorphized(),
            EarlyBinder::bind(func.ty(mir, tcx)),
        );
        let kind = match classify(tcx, ty) {
            Call::Direct => continue,
            Call::Unread => {
                complete = false;
                continue;
            }
            Call::Virtual => "virtual",
            Call::Pointer => "fn_pointer",
        };
        let Some(span) = site(tcx, &st.root, span, &mut st.names) else {
            complete = false;
            continue;
        };
        let origin = term
            .source_info
            .scope
            .inlined_instance(&mir.source_scopes)
            .map(|inlined| inlined.def_id())
            .filter(|&def| body::inside(st, tcx, def))
            .unwrap_or_else(|| instance.def_id());
        let source = module_of(tcx, origin);
        let module = st.names.def(tcx, source);
        let owner_file = match origin.as_local() {
            Some(local) => {
                let (hir, _, _) = tcx.hir_get_module(tcx.parent_module_from_def_id(local));
                items::span_file(tcx, st, hir.spans.inner_span.source_callsite())
            }
            None => items::file(tcx, st, origin),
        };
        let kind = st.names.text(kind);
        sites.insert(format!(
            "{{\"k\":\"indirect_call\",\"module\":{module},\"owner_file\":{owner_file},{span},\"kind\":{kind}}}"
        ));
    }
    complete
}
