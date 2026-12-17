// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The compiler's binding of written paths and its selected operations (AD-2190).

use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::{DefId, LocalDefId, CRATE_DEF_ID};
use rustc_hir::{ItemKind, Path, PathSegment, UseKind, UsePath, UseTree};
use rustc_middle::ty::{self, TyCtxt};
use rustc_span::{kw, FileName, Span, Symbol};
use std::collections::{BTreeSet, HashMap, HashSet};

use crate::items::absolute;
use crate::state::State;
#[path = "written_bindings.rs"]
mod bindings;
#[path = "written_cause.rs"]
mod cause;
#[path = "written_handovers.rs"]
mod handovers;
#[path = "written_ops.rs"]
mod ops;
#[path = "written_origin.rs"]
mod origin;
#[path = "written_signature.rs"]
mod signature;
#[path = "written_visit.rs"]
mod visit;
use cause::Cause;

pub(crate) fn module_of(tcx: TyCtxt<'_>, mut definition: DefId) -> DefId {
    while tcx.def_kind(definition) != DefKind::Mod {
        definition = tcx.parent(definition);
    }
    definition
}

struct Written<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    state: &'a mut State,
    lines: &'a mut Vec<String>,
    macros: BTreeSet<Span>,
    macro_bindings: HashMap<DefId, Vec<DefId>>,
    visited_items: HashSet<LocalDefId>,
    visited_bodies: HashSet<LocalDefId>,
    enum_routes: HashMap<(DefId, Symbol, DefId), Option<(DefId, Symbol)>>,
    unlocated: HashMap<DefId, u32>,
    analysis_pass: bool,
    handovers: Vec<Handover>,
}

pub(crate) type Handover = (DefId, Span, Vec<(usize, String)>);

// Rust 1.100 stores a grouped import's prefix only on its parent. Keep the
// resolved segments and spans, including the route through a public re-export.
fn use_leaves<'tcx>(
    tree: UseTree<'tcx>,
    id: LocalDefId,
    prefix: &mut Vec<PathSegment<'tcx>>,
    visit: &mut impl FnMut(LocalDefId, &UsePath<'_>, UseKind<'tcx>),
) {
    let len = prefix.len();
    match tree.kind {
        UseKind::Nested { items } => {
            prefix.extend_from_slice(tree.prefix.segments);
            for &(child, _, child_id) in items {
                use_leaves(child, child_id, prefix, visit);
            }
        }
        kind if prefix.is_empty() => visit(id, tree.prefix, kind),
        kind => {
            prefix.extend_from_slice(tree.prefix.segments);
            let path = Path {
                segments: prefix,
                ..*tree.prefix
            };
            visit(id, &path, kind);
        }
    }
    prefix.truncate(len);
}

pub(crate) fn write(
    tcx: TyCtxt<'_>,
    state: &mut State,
    lines: &mut Vec<String>,
    analysis_pass: bool,
) -> Vec<Handover> {
    let mut walk = Written {
        tcx,
        state,
        lines,
        macros: BTreeSet::new(),
        macro_bindings: HashMap::new(),
        visited_items: HashSet::new(),
        visited_bodies: HashSet::new(),
        enum_routes: HashMap::new(),
        unlocated: HashMap::new(),
        analysis_pass,
        handovers: Vec::new(),
    };
    for id in tcx.hir_crate_items(()).free_items() {
        let item = tcx.hir_item(id);
        if let ItemKind::Use(tree) = item.kind {
            use_leaves(
                tree,
                id.owner_id.def_id,
                &mut Vec::new(),
                &mut |_, path, kind| {
                    if let rustc_hir::UseKind::Single(ident) = kind {
                        if !path.span.is_dummy() && !path.span.from_expansion() {
                            let resolutions: Vec<_> = path.res.iter().flatten().copied().collect();
                            walk.record_enum_route_direct(
                                id.owner_id.def_id.to_def_id(),
                                path,
                                ident.name,
                                &resolutions,
                            );
                        }
                    }
                },
            );
        }
    }
    tcx.hir_visit_all_item_likes_in_crate(&mut walk);
    walk.bindings(
        CRATE_DEF_ID.to_def_id(),
        tcx.hir_root_module().spans.inner_span,
    );
    for id in tcx.hir_crate_items(()).free_items() {
        if let ItemKind::Mod(_, module) = tcx.hir_item(id).kind {
            walk.bindings(id.owner_id.def_id.to_def_id(), module.spans.inner_span);
        }
    }
    walk.check_coverage();
    walk.handovers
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
        if !path.starts_with(&self.state.root) {
            self.unlocated_site(source, from);
            return;
        }
        // The real path, as every other file of the facts (`items::relative`): a member that is a link.
        let rel = crate::items::relative(&self.state.root, &path);
        let file = self.state.names.text(&rel);
        let cause = cause.map_or(String::new(), |cause| {
            let mut proof = String::new();
            if let Cause::BoundCallback { field, signature } = &cause {
                proof.push_str(if *field {
                    r#","bound_field":true"#
                } else {
                    r#","bound_callback":true"#
                });
                if let Ok(text) = sm.span_to_snippet(span) {
                    let names = &mut self.state.names;
                    let item = names.text(&self.tcx.def_path_str(source));
                    let expression = names.text(text.trim());
                    let signature = names.text(signature);
                    proof.push_str(&format!(r#","callback":[{item},{expression},{signature}]"#));
                }
            }
            format!(",\"cause\":\"{}\"{proof}", cause.name())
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
            return;
        }
        if module_of(self.tcx, source) == provider {
            return;
        }
        let definition = self.nominal(def);
        let key = self.identity(definition);
        let (module, file) = self.module_ref(provider);
        let origin = self.reexport_origin(provider, name, def);
        let name = self.state.names.text(name.as_str());
        self.site(
            source,
            span,
            &format!("[0,{module},{file},{name},{key},{prefix},{origin}]"),
        );
    }
    fn namespace(&mut self, source: DefId, span: Span, module: DefId) {
        if crate::body::inside(self.state, self.tcx, module)
            && module_of(self.tcx, source) != module
        {
            let (name, key) = self.module_ref(module);
            self.site(source, span, &format!("[0,{name},{key},null,{key},true]"));
        }
    }
    fn publication(&mut self, source: DefId, span: Span, name: rustc_span::Symbol) {
        let name = self.state.names.text(name.as_str());
        self.site(source, span, &format!("[2,{name}]"));
    }
    fn path<R>(&mut self, path: &Path<'_, R>, source: DefId, end: &[Res], import: bool) {
        let mut provider = None;
        let mut enum_route = None;
        let mut enum_prefix = None;
        let segments = path.segments;
        let head = usize::from(
            segments
                .first()
                .is_some_and(|segment| segment.ident.name == kw::PathRoot),
        );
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
                        .or_else(|| self.enum_route(source, name, def).map(|(m, n)| (m, n, def)))
                        .or_else(|| {
                            // A same-module enum (`use LocalEnum::{A, B}`) crosses no module boundary.
                            let def_mod = module_of(self.tcx, def);
                            (def_mod == module_of(self.tcx, source)).then_some((def_mod, name, def))
                        });
                }
                let root = matches!(name, kw::Crate | kw::SelfLower | kw::Super | kw::PathRoot);
                if let Some(source) = author {
                    if index == head && !root && module && def.is_crate_root() {
                        self.external_head(source, span, name, def);
                    }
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
        (nominal, facade): (bool, Option<DefId>),
    ) {
        let mut inside = |def| crate::body::inside(self.state, self.tcx, def);
        let here = module_of(self.tcx, source);
        let external = !owner.is_some_and(&mut inside);
        let impl_module = implementation
            .filter(|&def| inside(def))
            .map(|def| module_of(self.tcx, def));
        let owner_module = owner.map(|def| module_of(self.tcx, def));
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
        let kind = self.tcx.def_kind(callable);
        let selected = match kind {
            DefKind::Field => owner == Some(self.tcx.parent(callable)),
            DefKind::AssocFn | DefKind::AssocConst | DefKind::AssocTy => owner.is_some_and(|id| {
                self.tcx.inherent_impl_of_assoc(callable).is_some()
                    || self.tcx.trait_of_assoc(callable) == Some(id)
            }),
            _ => false,
        };
        let field = selected && kind == DefKind::Field;
        let visibility = if field {
            if self.tcx.visibility(callable).is_public() {
                ",true"
            } else {
                ",false"
            }
        } else {
            ""
        };
        let member = if selected {
            self.state
                .names
                .text(self.tcx.item_name(callable).as_str())
                .to_string()
        } else {
            "null".to_owned()
        };
        let facade = facade.map_or_else(
            || "null".to_owned(),
            |module| format!("[{}]", self.identity(module)),
        );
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
            "[1,{module},{owner_file},{name},{owner_id},{callable_id},{external},{},{facade},{implementation},{member},{field}{visibility}]",
            nominal || inherent_module.is_some()
        ));
    }
}

impl<'tcx> Written<'_, 'tcx> {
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
        let parent = self.tcx.parent(source);
        if self.tcx.def_kind(parent) != DefKind::Mod {
            self.unresolved(source, span, Cause::UnresolvedBinding);
            return;
        }
        let parent = parent.expect_local();
        let imported = |child: &rustc_middle::middle::resolve::ModChild| {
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
