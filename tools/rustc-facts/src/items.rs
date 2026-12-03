// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind compiler definitions to source files and modules.

use crate::state::State;
use rustc_hir::def_id::DefId;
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
