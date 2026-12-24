// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Record what the walk found in the expansion of each written macro call.

use rustc_ast::MacCall;
use rustc_hir::def::Res;
use rustc_hir::def_id::{CrateNum, DefId, CRATE_DEF_ID, LOCAL_CRATE};
use rustc_hir::{find_attr, ItemKind};
use rustc_span::hygiene::{ExpnData, ExpnKind, MacroKind};
use rustc_span::{kw, sym, BytePos, FileName, LocalExpnId, Span, DUMMY_SP};
use std::collections::BTreeSet;
use std::sync::Mutex;

use super::{module_of, Cause, Written};
use crate::items::absolute;

/// One result of a node that a macro wrote. A call without a site needs a reason for each node.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Found {
    /// The inventory has a row at the call: a bound site or an unresolved one.
    Site,
    /// A literal, a local value, a definition, or an operator on a primitive type without a method callee.
    Language,
    /// The target is code of the toolchain. An impl that it runs is behind the door of its type
    /// (AD-2260 rule 2): formatting, `vec![x; n]`.
    StandardLibrary,
    /// The target is code of a crate outside the workspace.
    OutsideCrate,
    /// The target is in the module of the call.
    SameModule,
    /// The parser read the call and the compiler never expanded it: a `cfg` removed it.
    NotBuilt,
    /// The walk skipped a node, or it found none. The collector must give a gap.
    Unread,
}

impl Found {
    fn name(self) -> &'static str {
        match self {
            Self::Site => "site",
            Self::Language => "language",
            Self::StandardLibrary => "standard_library",
            Self::OutsideCrate => "outside_crate",
            Self::SameModule => "same_module",
            Self::NotBuilt => "not_built",
            Self::Unread => "unread",
        }
    }
}

/// A written call: its position, the module that holds it and the results of its nodes.
pub(super) struct Call {
    span: Span,
    module: DefId,
    found: BTreeSet<Found>,
}

type Place = (String, usize, usize);

/// Each function-like call that the parser read before a `cfg` was applied.
static WRITTEN: Mutex<BTreeSet<Place>> = Mutex::new(BTreeSet::new());

pub(crate) fn remember(place: Place) {
    if let Ok(mut calls) = WRITTEN.lock() {
        calls.insert(place);
    }
}

/// The first name in the path of a call.
pub(crate) fn name(call: &MacCall) -> Option<Span> {
    let mut names = call.path.segments.iter().map(|segment| segment.ident);
    names
        .find(|name| name.name != kw::PathRoot)
        .map(|name| name.span)
}

/// The expansions that wrote the node, the inner one first. Other code can have the position of a call, so
/// only this chain shows that a node is part of it. A derive writes code of its own: the chain ends there.
fn expansions(mut node: Span) -> impl Iterator<Item = u32> {
    std::iter::from_fn(move || {
        let expansion = node.from_expansion().then(|| node.ctxt().outer_expn())?;
        let data = expansion.expn_data();
        node = data.call_site;
        (!matches!(data.kind, ExpnKind::Macro(MacroKind::Derive, _))).then_some(expansion)
    })
    .filter_map(|expansion| Some(expansion.as_local()?.as_u32()))
}

/// A derive writes code of its own. It belongs to the door of its type (AD-2260 rule 2).
fn derives(mut span: Span) -> bool {
    while span.from_expansion() {
        let data = span.ctxt().outer_expn_data();
        if matches!(data.kind, ExpnKind::Macro(MacroKind::Derive, _)) {
            return true;
        }
        span = data.call_site;
    }
    false
}

/// The innermost module that holds the call. The crate root holds code of an `include!`.
fn module_at(modules: &[(DefId, Span)], call: Span) -> DefId {
    let call = call.source_callsite();
    let within = |span: &Span| span.lo() <= call.lo() && call.hi() <= span.hi();
    modules
        .iter()
        .filter(|(_, span)| within(span))
        .min_by_key(|(_, span)| span.hi().0 - span.lo().0)
        .map_or(CRATE_DEF_ID.to_def_id(), |(module, _)| *module)
}

impl<'tcx> Written<'_, 'tcx> {
    /// List each written function-like call that the compiler expanded.
    pub(super) fn macro_calls(&mut self) {
        // The compiler gives no count of its expansions: a new one marks the end of the list.
        let end = self.tcx.with_stable_hashing_context(|context| {
            let edition = self.tcx.sess.edition();
            let marker = ExpnData::default(ExpnKind::Root, DUMMY_SP, edition, None, None);
            LocalExpnId::fresh(marker, context)
        });
        let modules = self.modules();
        for index in 0..end.as_u32() {
            let data = LocalExpnId::from_u32(index).expn_data();
            let (ExpnKind::Macro(MacroKind::Bang, _), Some(definition)) =
                (&data.kind, data.macro_def_id)
            else {
                continue;
            };
            if derives(data.call_site) || self.outside_call(data.call_site).is_some() {
                continue;
            }
            let module = module_at(&modules, data.call_site);
            // The compiler itself writes the result of a builtin macro. It can end in the literal of an outer
            // `concat!`, without a node of its own. The file of an `include!` is code.
            let builtin = find_attr!(self.tcx, definition, RustcBuiltinMacro { .. })
                && self.tcx.item_name(definition) != sym::include;
            let found = builtin.then_some(Found::Language).into_iter().collect();
            let span = data.call_site;
            self.calls.insert(
                index,
                Call {
                    span,
                    module,
                    found,
                },
            );
            if !data.call_site.from_expansion()
                && !crate::body::inside(self.state, self.tcx, definition)
                && self.macros.insert(data.call_site)
            {
                self.external_macro(module, &data);
            }
        }
    }

    /// The modules of the crate with their source, the crate root first.
    fn modules(&self) -> Vec<(DefId, Span)> {
        let root = self.tcx.hir_root_module().spans.inner_span;
        let mut modules = vec![(CRATE_DEF_ID.to_def_id(), root)];
        for id in self.tcx.hir_crate_items(()).free_items() {
            if let ItemKind::Mod(_, module) = self.tcx.hir_item(id).kind {
                // A module that a macro writes can have the position of the call. It does not hold the call.
                if module.spans.inner_span.from_expansion() {
                    continue;
                }
                modules.push((id.owner_id.def_id.to_def_id(), module.spans.inner_span));
            }
        }
        modules
    }

    /// Whether the code comes from a written function-like call.
    pub(super) fn in_call(&self, span: Span) -> bool {
        expansions(span).any(|call| self.calls.contains_key(&call))
    }

    /// The node that a site stands for.
    fn node(&self, span: Span) -> Span {
        match self.node {
            Some((site, node)) if site == span => node,
            _ => span,
        }
    }

    /// Note the result at each written call that wrote the node.
    pub(super) fn found(&mut self, span: Span, found: Found) {
        for call in expansions(self.node(span)) {
            if let Some(known) = self.calls.get_mut(&call) {
                known.found.insert(found);
            }
        }
    }

    /// Note a target that gives no site. A workspace target of another module needs one.
    pub(super) fn found_target(&mut self, source: DefId, span: Span, target: DefId) {
        let found = if !crate::body::inside(self.state, self.tcx, target) {
            if self.toolchain(target.krate) {
                Found::StandardLibrary
            } else {
                Found::OutsideCrate
            }
        } else if module_of(self.tcx, target) == module_of(self.tcx, source) {
            Found::SameModule
        } else if self.outside_call(self.node(span)).is_some() {
            Found::Unread
        } else {
            // The author wrote this name. Its `use` or the module path is the door.
            return;
        };
        self.found(span, found);
    }

    /// Note the target of a path. `sites` is the number of rows before the path was read.
    pub(super) fn found_path(&mut self, source: DefId, span: Span, end: &[Res], sites: usize) {
        for res in end {
            match *res {
                Res::Def(_, target) if self.lines.len() == sites => {
                    self.found_target(source, span, target);
                }
                _ => self.found(span, Found::Language),
            }
        }
    }

    pub(super) fn toolchain(&self, krate: CrateNum) -> bool {
        if krate == LOCAL_CRATE {
            return false;
        }
        let sysroot = self.tcx.sess.opts.sysroot.path();
        let mut paths = self.tcx.used_crate_source(krate).paths().peekable();
        paths.peek().is_some() && paths.all(|path| path.starts_with(sysroot))
    }

    /// Write one row for each call: its position and the results. Without a result the call was not read.
    pub(super) fn macro_rows(&mut self) {
        let mut rows = BTreeSet::new();
        let mut expanded = BTreeSet::new();
        for call in std::mem::take(&mut self.calls).into_values() {
            let Call {
                span,
                module,
                mut found,
            } = call;
            let place = self.place(span);
            let Some(place) = place.filter(|place| place.0.starts_with(&self.state.root)) else {
                // No file of the scan can hold the result: the module gets an unresolved row.
                self.unresolved(module, span, Cause::MacroGenerated);
                continue;
            };
            if found.is_empty() {
                found.insert(Found::Unread);
            }
            expanded.insert(place.clone());
            rows.insert((place, found));
        }
        let written = WRITTEN
            .lock()
            .map(|calls| calls.clone())
            .unwrap_or_default();
        for place in written {
            if !expanded.contains(&place) {
                rows.insert((place, BTreeSet::from([Found::NotBuilt])));
            }
        }
        for ((path, line, column), found) in rows {
            let file = crate::items::relative(&self.state.root, &path);
            let file = self.state.names.text(&file);
            let found: Vec<_> = found
                .iter()
                .map(|one| format!("\"{}\"", one.name()))
                .collect();
            self.lines.push(format!(
                r#"{{"k":"macro_call","file":{file},"line":{line},"col":{column},"found":[{}]}}"#,
                found.join(",")
            ));
        }
    }

    /// The place of the first name in the path of the macro, as the syntax scan cites it.
    fn place(&self, call: Span) -> Option<Place> {
        let sources = self.tcx.sess.source_map();
        let absolute_path = sources
            .span_to_snippet(call)
            .is_ok_and(|text| text.starts_with("::"));
        let head = call.lo() + BytePos(if absolute_path { 2 } else { 0 });
        let start = sources.lookup_char_pos(head);
        let FileName::Real(_) = start.file.name else {
            return None;
        };
        let path = absolute(&start.file.name.prefer_local_unconditionally().to_string());
        Some((path, start.line, start.col.0))
    }
}
