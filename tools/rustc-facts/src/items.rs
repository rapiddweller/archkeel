// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind compiler definitions to source files and modules.

use crate::state::State;
use rustc_hir::def::DefKind;
use rustc_hir::def_id::{DefId, LocalModDefId};
use rustc_hir::ItemKind;
use rustc_middle::ty::TyCtxt;

pub(crate) fn file(tcx: TyCtxt<'_>, st: &mut State, d: DefId) -> u32 {
    if let Some(id) = st.files.get(&d) {
        return *id;
    }
    let id = span_file(tcx, st, tcx.def_span(d).source_callsite());
    st.files.insert(d, id);
    id
}

pub(crate) fn span_file(tcx: TyCtxt<'_>, st: &mut State, span: rustc_span::Span) -> u32 {
    let name = tcx.sess.source_map().span_to_filename(span);
    let text = relative(&st.root, &name.prefer_local_unconditionally().to_string());
    st.names.text(&text)
}

pub(crate) fn module(tcx: TyCtxt<'_>, st: &mut State, def: LocalModDefId) -> (u32, u32) {
    let id = st.names.def(tcx, def.to_def_id());
    if st.names.binary_root.is_none() {
        return (id, file(tcx, st, def.to_def_id()));
    }
    if let Some(&file) = st.binary_modules.get(&id) {
        return (id, file);
    }
    // An out-of-line module's definition span names the declaration, not its body.
    let (hir, _, _) = tcx.hir_get_module(def);
    let file = span_file(tcx, st, hir.spans.inner_span);
    st.binary_modules.insert(id, file);
    (id, file)
}

fn working_directory() -> &'static str {
    static CWD: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    CWD.get_or_init(|| {
        std::env::current_dir()
            .map(|d| d.display().to_string())
            .unwrap_or_default()
    })
}

pub(crate) fn absolute(path: &str) -> String {
    let p = path.replace('\\', "/");
    let full = if std::path::Path::new(&p).is_absolute() {
        p
    } else {
        format!("{}/{p}", working_directory().replace('\\', "/"))
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in full.split('/') {
        match part {
            "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

pub(crate) fn relative(root: &str, path: &str) -> String {
    let abs = absolute(path);
    abs.strip_prefix(root).map(str::to_string).unwrap_or(abs)
}

fn runs_code(tcx: TyCtxt<'_>, did: DefId, trait_id: Option<DefId>) -> bool {
    let own = tcx
        .associated_item_def_ids(did)
        .iter()
        .any(|i| tcx.def_kind(*i) == DefKind::AssocFn);
    let inherited = trait_id.is_some_and(|t| {
        tcx.associated_item_def_ids(t)
            .iter()
            .any(|i| tcx.def_kind(*i) == DefKind::AssocFn && tcx.defaultness(*i).has_value())
    });
    own || inherited
}

pub(crate) fn items(tcx: TyCtxt<'_>, st: &mut State, out: &mut Vec<String>) {
    for id in tcx.hir_free_items() {
        let item = tcx.hir_item(id);
        if !matches!(item.kind, ItemKind::Impl(_)) {
            continue;
        }
        let did = item.owner_id.to_def_id();
        let tr = tcx
            .impl_opt_trait_ref(did)
            .map(|t| t.instantiate_identity().skip_norm_wip().def_id);
        let (m, _) = module(tcx, st, tcx.parent_module_from_def_id(did.expect_local()));
        out.push(format!(
            "{{\"k\":\"impl\",\"m\":{m},\"run\":{}}}",
            runs_code(tcx, did, tr)
        ));
    }
}
