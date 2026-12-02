// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The compiler's binding of written paths and its selected operations (AD-2190).

use rustc_hir::attrs::CrateType;
use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::{DefId, CRATE_DEF_ID};
use rustc_hir::intravisit::{self, Visitor};
use rustc_hir::{AmbigArg, Expr, HirId, Item, ItemKind, Node, Path, QPath, TyKind, UseKind};
use rustc_middle::hir::nested_filter::OnlyBodies;
use rustc_middle::ty::{self, TyCtxt};
use rustc_span::{kw, sym, FileName, Span, Symbol};
use std::collections::{BTreeSet, HashMap};

use crate::items::absolute;
use crate::selected::module_of;
use crate::state::State;
#[path = "written_bindings.rs"]
mod bindings;
#[path = "written_cause.rs"]
mod cause;
#[path = "written_ops.rs"]
mod ops;
#[path = "written_origin.rs"]
mod origin;
use cause::Cause;

struct Written<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    state: &'a mut State,
    lines: &'a mut Vec<String>,
    macros: BTreeSet<Span>,
    macro_bindings: HashMap<DefId, Vec<DefId>>,
    modules: Vec<(DefId, Span)>,
    enum_routes: HashMap<(DefId, Symbol, DefId), Option<(DefId, Symbol)>>,
    unlocated: HashMap<DefId, u32>,
}

pub(crate) fn write(tcx: TyCtxt<'_>, state: &mut State, lines: &mut Vec<String>) {
    let mut walk = Written {
        tcx,
        state,
        lines,
        macros: BTreeSet::new(),
        macro_bindings: HashMap::new(),
        modules: Vec::new(),
        enum_routes: HashMap::new(),
        unlocated: HashMap::new(),
    };
    walk.modules.push((
        CRATE_DEF_ID.to_def_id(),
        tcx.hir_root_module().spans.inner_span,
    ));
    tcx.hir_visit_all_item_likes_in_crate(&mut walk);
    for (module, span) in std::mem::take(&mut walk.modules) {
        walk.bindings(module, span);
    }
}

impl<'tcx> Written<'_, 'tcx> {
    fn identity(&mut self, def: DefId) -> u32 {
        let hash = self.tcx.def_path_hash(def);
        self.state.names.text(&format!(
            "{:016x}{:016x}",
            hash.stable_crate_id().as_u64(),
            hash.local_hash().as_u64()
        ))
    }
    fn nominal(&self, def: DefId) -> DefId {
        match self.tcx.def_kind(def) {
            DefKind::Ctor(..) => self.tcx.parent(def),
            DefKind::TyAlias => {
                let env = ty::TypingEnv::post_analysis(self.tcx, def);
                let target = self.tcx.type_of(def).instantiate_identity();
                match self
                    .tcx
                    .try_normalize_erasing_regions(env, target)
                    .map(|ty| *ty.kind())
                {
                    Ok(ty::Adt(adt, _)) => adt.did(),
                    _ => def,
                }
            }
            _ => def,
        }
    }
    fn module_ref(&mut self, module: DefId) -> (u32, u32) {
        let name = self.state.names.def(self.tcx, module);
        (name, self.identity(module))
    }
    fn site(&mut self, source: DefId, span: Span, value: &str) {
        self.site_with_cause(source, span, value, None);
    }
    fn unresolved(&mut self, source: DefId, span: Span, cause: Cause) {
        self.site_with_cause(source, span, "null", Some(cause));
    }
    fn site_with_cause(&mut self, source: DefId, span: Span, value: &str, cause: Option<Cause>) {
        let from = self.identity(module_of(self.tcx, source));
        let sm = self.tcx.sess.source_map();
        let (start, end) = (sm.lookup_char_pos(span.lo()), sm.lookup_char_pos(span.hi()));
        if start.line == 0
            || start.file.name != end.file.name
            || !matches!(start.file.name, FileName::Real(_))
        {
            self.unlocated_site(source, from);
            return;
        }
        let path = absolute(&start.file.name.prefer_local_unconditionally().to_string());
        let Some(rel) = path.strip_prefix(&self.state.root) else {
            self.unlocated_site(source, from);
            return;
        };
        let file = self.state.names.text(rel);
        let cause = cause.map_or(String::new(), |cause| {
            format!(",\"cause\":\"{}\"", cause.name())
        });
        self.lines.push(format!(
            "{{\"k\":\"door_site\",\"from\":{from},\"file\":{file},\"line\":{},\"col\":{},\"end_line\":{},\"end_col\":{},\"site\":{value}{cause}}}",
            start.line, start.col.0, end.line, end.col.0
        ));
    }
    fn unlocated_site(&mut self, source: DefId, from: u32) {
        let owner = self.identity(source);
        let ordinal = self.unlocated.entry(source).or_default();
        *ordinal += 1;
        self.lines.push(format!(
            r#"{{"k":"door_unlocated","from":{from},"owner":{owner},"ordinal":{ordinal},"cause":"unlocated_span"}}"#
        ));
    }
    fn entry(
        &mut self,
        source: DefId,
        span: Span,
        provider: DefId,
        name: rustc_span::Symbol,
        def: DefId,
        prefix: bool,
    ) {
        if !crate::body::inside(self.state, self.tcx, provider) {
            self.external(source, span, provider.krate);
            return;
        }
        if module_of(self.tcx, source) == provider {
            return;
        }
        let definition = self.nominal(def);
        let key = self.identity(definition);
        let (module, file) = self.module_ref(provider);
        let name = self.state.names.text(name.as_str());
        self.site(
            source,
            span,
            &format!("[0,{module},{file},{name},{key},{prefix}]"),
        );
    }
    fn namespace(&mut self, source: DefId, span: Span, module: DefId) {
        if !crate::body::inside(self.state, self.tcx, module) {
            self.external(source, span, module.krate);
        } else if module_of(self.tcx, source) != module {
            let (name, key) = self.module_ref(module);
            self.site(source, span, &format!("[0,{name},{key},null,{key},true]"));
        }
    }
    fn external(&mut self, source: DefId, span: Span, krate: rustc_hir::def_id::CrateNum) -> bool {
        let name = self.tcx.crate_name(krate);
        if !matches!(name, sym::std | sym::core | sym::alloc)
            && !self
                .tcx
                .extern_crate(krate)
                .is_some_and(|dep| dep.is_direct())
        {
            return false;
        }
        let name = self.state.names.text(name.as_str());
        let identity = self.identity(krate.as_def_id());
        self.site(source, span, &format!("[3,{name},{identity}]"));
        true
    }
    fn publication(&mut self, source: DefId, span: Span, name: rustc_span::Symbol) {
        let name = self.state.names.text(name.as_str());
        self.site(source, span, &format!("[2,{name}]"));
    }
    fn path<R>(&mut self, path: &Path<'tcx, R>, source: DefId, end: &[Res], import: bool) {
        let mut provider = None;
        let mut enum_route = None;
        let mut enum_prefix = None;
        let segments = path.segments;
        for (index, segment) in segments.iter().enumerate() {
            let span = segment.ident.span;
            let name = segment.ident.name;
            let author = self.origin(source, span);
            let last = index + 1 == segments.len();
            let resolutions = if last {
                end
            } else {
                std::slice::from_ref(&segment.res)
            };
            let mut next = None;
            for &res in resolutions {
                let Res::Def(kind, def) = res else {
                    if let Some(author) = author.filter(|_| {
                        res == Res::Err
                            && !matches!(name, kw::PathRoot | kw::Super | kw::SelfLower | kw::Crate)
                    }) {
                        self.unresolved(author, span, Cause::UnresolvedBinding);
                    }
                    continue;
                };
                let module = kind == DefKind::Mod;
                if kind == DefKind::Enum && !last {
                    if crate::body::inside(self.state, self.tcx, def) {
                        enum_prefix = Some(def);
                    }
                    enum_route = provider
                        .map(|module| (module, name, def))
                        .or_else(|| self.enum_route(source, name, def).map(|(m, n)| (m, n, def)));
                }
                let root = matches!(name, kw::Crate | kw::SelfLower | kw::Super | kw::PathRoot);
                if let Some(source) = author {
                    if let Some(provider) = provider {
                        if !root {
                            if module
                                && self.tcx.opt_parent(def) == Some(provider)
                                && self.tcx.item_name(def) == name
                            {
                                if last {
                                    self.namespace(source, span, def);
                                }
                            } else {
                                self.entry(source, span, provider, name, def, !last && module);
                            }
                        }
                    } else if last && import && !root {
                        if module {
                            self.namespace(source, span, def);
                        } else if let Some((module, enum_name, enumeration)) = enum_route {
                            let variant = self.nominal(def);
                            if self.tcx.def_kind(variant) == DefKind::Variant
                                && self.tcx.parent(variant) == enumeration
                            {
                                self.entry(source, span, module, enum_name, enumeration, false);
                            } else {
                                self.unresolved(source, span, Cause::UnresolvedBinding);
                            }
                        } else if enum_prefix.is_some_and(|enumeration| {
                            let variant = self.nominal(def);
                            self.tcx.def_kind(variant) == DefKind::Variant
                                && self.tcx.parent(variant) == enumeration
                        }) {
                            self.unresolved(source, span, Cause::UnresolvedBinding);
                        } else {
                            let parent = module_of(self.tcx, def);
                            self.entry(source, span, parent, name, def, false);
                        }
                    }
                }
                if module {
                    next = Some(def);
                }
            }
            provider = next;
        }
    }
    fn operation(
        &mut self,
        source: DefId,
        span: Span,
        callable: DefId,
        owner: Option<DefId>,
        implementation: Option<DefId>,
        nominal: bool,
    ) {
        let mut inside = |def| crate::body::inside(self.state, self.tcx, def);
        let here = module_of(self.tcx, source);
        let external = !owner.is_some_and(&mut inside);
        let impl_module = implementation
            .filter(|&def| inside(def))
            .map(|def| module_of(self.tcx, def));
        let owner_module = owner.map(|def| module_of(self.tcx, def));
        if let Some(owner) = owner.filter(|_| nominal && external) {
            if !self.external(source, span, owner.krate) {
                self.unresolved(source, span, Cause::UnresolvedBinding);
            }
        }
        let inherent_module = self
            .tcx
            .inherent_impl_of_assoc(callable)
            .and(impl_module)
            .filter(|module| Some(*module) != owner_module);
        if (!nominal || external || owner_module == Some(here))
            && impl_module.is_none_or(|module| module == here || Some(module) == owner_module)
        {
            return;
        }
        let owner_id = owner.map_or_else(
            || String::from("null"),
            |owner| self.identity(owner).to_string(),
        );
        let callable_id = self.identity(callable);
        let facade = self.identity(owner.unwrap_or(callable).krate.as_def_id());
        let name = self
            .state
            .names
            .text(self.tcx.item_name(owner.unwrap_or(callable)).as_str());
        let (module, owner_file) =
            self.module_ref(inherent_module.or(owner_module).unwrap_or(here));
        let implementation = impl_module.map_or_else(
            || String::from("null"),
            |module| {
                let (name, file) = self.module_ref(module);
                format!("[{name},{file}]")
            },
        );
        self.site(source, span, &format!(
            "[1,{module},{owner_file},{name},{owner_id},{callable_id},{external},{},{facade},{implementation}]",
            nominal || inherent_module.is_some()
        ));
    }
}

impl<'tcx> Visitor<'tcx> for Written<'_, 'tcx> {
    type NestedFilter = OnlyBodies;

    fn maybe_tcx(&mut self) -> TyCtxt<'tcx> {
        self.tcx
    }
    fn visit_item(&mut self, item: &'tcx Item<'tcx>) {
        let source = item.owner_id.def_id.to_def_id();
        if matches!(self.tcx.def_kind(source), DefKind::Macro(_))
            && self.tcx.def_kind(self.tcx.parent(source)) == DefKind::Mod
        {
            self.macro_bindings
                .entry(self.tcx.parent(source))
                .or_default()
                .push(source);
        }
        match item.kind {
            ItemKind::Mod(_, body) => self.modules.push((source, body.spans.inner_span)),
            ItemKind::ExternCrate(..) => self.extern_crate(item),
            ItemKind::Use(path, kind) => {
                let resolutions: Vec<_> = path.res.iter().flatten().copied().collect();
                if let UseKind::Single(ident) = kind {
                    self.record_enum_route(source, path, ident.name, &resolutions);
                }
                if kind != UseKind::ListStem {
                    self.path(path, source, &resolutions, true);
                }
                if let Some(author) = self.origin(source, item.span) {
                    let public = self.tcx.parent(source) == CRATE_DEF_ID.to_def_id()
                        && self.tcx.visibility(source).is_public()
                        && self
                            .tcx
                            .crate_types()
                            .iter()
                            .any(|kind| *kind != CrateType::Executable);
                    match kind {
                        UseKind::Glob => {
                            self.glob(author, source, path.span, &resolutions);
                            if public {
                                let module = module_of(self.tcx, source).expect_local();
                                for child in self.tcx.module_children_local(module) {
                                    if child.vis.is_public()
                                        && child.reexport_chain.first().and_then(|entry| entry.id())
                                            == Some(source)
                                    {
                                        self.publication(author, path.span, child.ident.name);
                                    }
                                }
                            }
                        }
                        UseKind::Single(ident) if public && ident.name != kw::Underscore => {
                            self.publication(author, ident.span, ident.name);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        intravisit::walk_item(self, item);
    }
    fn visit_path(&mut self, path: &Path<'tcx>, at: HirId) {
        self.path(path, at.owner.def_id.to_def_id(), &[path.res], false);
        intravisit::walk_path(self, path);
    }
    fn visit_qpath(&mut self, path: &'tcx QPath<'tcx>, at: HirId, _: Span) {
        let associated = match path {
            QPath::TypeRelative(..) if matches!(self.tcx.hir_node(at), Node::Ty(_)) => None,
            QPath::TypeRelative(base, segment) => {
                let implicit_owner = matches!(base.kind, TyKind::Path(QPath::Resolved(_, path))
                    if matches!(path.res, Res::SelfTyAlias { .. } | Res::SelfTyParam { .. }));
                Some((*segment, implicit_owner))
            }
            QPath::Resolved(_, binding) if matches!(binding.res, Res::Def(DefKind::AssocFn, _)) => {
                binding.segments.last().map(|segment| (segment, false))
            }
            _ => None,
        };
        if let Some((segment, implicit_owner)) = associated {
            let source = at.owner.def_id.to_def_id();
            if crate::body::derived(self.tcx, source) {
                return;
            }
            if let Some(source) = self.origin(source, segment.ident.span) {
                if let Some(types) = self.typeck(at) {
                    match types.qpath_res(path, at) {
                        Res::Def(DefKind::AssocFn | DefKind::AssocConst { .. }, def) => {
                            self.bound_operation(
                                source,
                                segment.ident.span,
                                at,
                                def,
                                types.node_args(at),
                                implicit_owner,
                            );
                        }
                        Res::Err => {
                            self.unresolved(source, segment.ident.span, Cause::UnresolvedBinding)
                        }
                        _ => {}
                    }
                } else if segment.res == Res::Err {
                    self.unresolved(source, segment.ident.span, Cause::NoTypeck);
                }
            }
        }
        intravisit::walk_qpath(self, path, at);
    }
    fn visit_ty(&mut self, ty: &'tcx rustc_hir::Ty<'tcx, AmbigArg>) {
        self.type_path(ty.as_unambig_ty());
        intravisit::walk_ty(self, ty);
    }
    fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
        self.expression(expr);
        intravisit::walk_expr(self, expr);
    }
}

impl<'tcx> Written<'_, 'tcx> {
    fn extern_crate(&mut self, item: &Item<'tcx>) {
        let Some(krate) = self.tcx.extern_mod_stmt_cnum(item.owner_id.def_id) else {
            return;
        };
        if !crate::body::inside(self.state, self.tcx, krate.as_def_id()) {
            if let Some(author) = self.origin(item.owner_id.def_id.to_def_id(), item.span) {
                self.external(author, item.span, krate);
            }
        }
    }

    fn glob(&mut self, source: DefId, declaration: DefId, span: Span, resolutions: &[Res]) {
        if matches!(resolutions, [Res::Def(DefKind::Enum, _)]) {
            return; // The written enum path checks the owner of all of its variants.
        }
        let [Res::Def(DefKind::Mod, module)] = resolutions else {
            self.unresolved(source, span, Cause::UnresolvedBinding);
            return;
        };
        if !crate::body::inside(self.state, self.tcx, *module) {
            return;
        }
        let parent = self.tcx.parent(declaration);
        if self.tcx.def_kind(parent) != DefKind::Mod {
            self.unresolved(source, span, Cause::UnresolvedBinding);
            return;
        }
        let parent = parent.expect_local();
        let imported = |child: &rustc_middle::metadata::ModChild| {
            child.reexport_chain.first().and_then(|hop| hop.id()) == Some(declaration)
        };
        let ambiguous = self
            .tcx
            .resolutions(())
            .ambig_module_children
            .get(&parent)
            .is_some_and(|children| {
                children
                    .iter()
                    .any(|child| imported(&child.main) || imported(&child.second))
            });
        if ambiguous {
            self.unresolved(source, span, Cause::UnresolvedBinding);
        }
        for child in self
            .tcx
            .module_children_local(parent)
            .iter()
            .filter(|child| imported(child))
        {
            if let Res::Def(_, def) = child.res {
                self.entry(source, span, *module, child.ident.name, def, false);
            }
        }
    }
}
