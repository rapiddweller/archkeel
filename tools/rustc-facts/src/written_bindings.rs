// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The compiler's module bindings for written doors.

use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::{CrateNum, DefId, LocalDefId};
use rustc_hir::{HirId, Item, ItemKind, Node, PathSegment, QPath, TyKind, UseKind};
use rustc_metadata::creader::CStore;
use rustc_middle::middle::resolve::ModChild;
use rustc_middle::ty::{self, TyCtxt};
use rustc_span::{Span, Symbol};
use std::collections::HashSet;

use super::{module_of, Cause, Written};

fn module_children(tcx: TyCtxt<'_>, module: DefId) -> &[ModChild] {
    match module.as_local() {
        Some(local) => tcx.module_children_local(local),
        None => tcx.module_children(module),
    }
}

/// Each name that the crate binds in some scope. A path head that is not in the set comes from the extern
/// prelude: no item can shadow it.
pub(super) fn bound_names(tcx: TyCtxt<'_>) -> HashSet<Symbol> {
    let mut names = HashSet::new();
    for id in tcx.hir_crate_items(()).free_items() {
        let item = tcx.hir_item(id);
        let ItemKind::Use(tree) = item.kind else {
            names.extend(item.kind.ident().map(|ident| ident.name));
            continue;
        };
        super::use_leaves(
            tree,
            id.owner_id.def_id,
            &mut Vec::new(),
            &mut |_, path, kind| {
                if let UseKind::Single(ident) = kind {
                    names.insert(ident.name);
                    return;
                }
                for res in path.res.iter().flatten() {
                    match res {
                        Res::Def(DefKind::Enum, def) => {
                            names.extend(tcx.adt_def(*def).variants().iter().map(|one| one.name));
                        }
                        // The items of a local module are in the set already.
                        Res::Def(_, def) if !def.is_local() => {
                            names
                                .extend(tcx.module_children(*def).iter().map(|one| one.ident.name));
                        }
                        _ => {}
                    }
                }
            },
        );
    }
    names
}

impl<'tcx> Written<'_, 'tcx> {
    pub(super) fn external_head(&mut self, source: DefId, span: Span, name: Symbol, def: DefId) {
        // An imported module can bind to a different crate root. Its import owns that route.
        if self.extern_binding(name) == Some(def.krate) {
            self.external(source, span, def.krate, None);
        }
    }

    pub(super) fn glob(
        &mut self,
        source: DefId,
        declaration: LocalDefId,
        span: Span,
        path: &rustc_hir::UsePath<'_>,
        resolutions: &[Res],
    ) {
        if let [Res::Def(DefKind::Enum, enumeration)] = resolutions {
            let Some(names) = self.tcx.resolutions(()).glob_map.get(&declaration) else {
                return;
            };
            let Some((source, span)) = path
                .segments
                .last()
                .and_then(|last| self.site_origin(source, last.ident.span))
            else {
                return;
            };
            let route = self.enum_path_route(path.segments, *enumeration);
            for &name in names {
                self.entry(source, span, route, *enumeration, false, Some(name));
            }
            return;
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
        let imported = |child: &ModChild| {
            child.reexport_chain.first().and_then(|hop| hop.id()) == Some(declaration.to_def_id())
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
                self.entry(
                    source,
                    span,
                    Some((*module, child.ident.name)),
                    def,
                    false,
                    None,
                );
            }
        }
    }

    pub(super) fn extern_binding(&self, name: Symbol) -> Option<CrateNum> {
        CStore::from_tcx(self.tcx).resolved_extern_crate(name)
    }

    pub(super) fn external(
        &mut self,
        source: DefId,
        span: Span,
        krate: CrateNum,
        macro_path: Option<Symbol>,
    ) {
        if crate::body::inside(self.state, self.tcx, krate.as_def_id()) {
            return;
        }
        let name = self.tcx.crate_name(krate);
        let name = self.state.names.text(name.as_str());
        let identity = self.identity(krate.as_def_id());
        let binding = if let Some(path) = macro_path {
            let path = self.state.names.text(path.as_str());
            format!("[3,{name},{identity},{path}]")
        } else {
            format!("[3,{name},{identity}]")
        };
        self.site(source, span, &binding);
    }

    pub(super) fn extern_crate(&mut self, item: &Item<'tcx>) {
        let Some(krate) = self.tcx.extern_mod_stmt_cnum(item.owner_id.def_id) else {
            return;
        };
        let source = item.owner_id.def_id.to_def_id();
        if let Some((author, span)) = self.site_origin(source, item.span) {
            self.external(author, span, krate, None);
        }
    }
}

impl<'tcx> Written<'_, 'tcx> {
    pub(super) fn reexport_origin(&mut self, provider: DefId, name: Symbol, def: DefId) -> String {
        if self.tcx.def_kind(def) == DefKind::Mod || !crate::body::inside(self.state, self.tcx, def)
        {
            return "null".to_owned();
        }
        let module = super::module_of(self.tcx, def);
        let original = self.tcx.item_name(def);
        if module == provider && original == name {
            return "null".to_owned();
        }
        let module = self.identity(module);
        let original = self.state.names.text(original.as_str());
        format!("[{module},{original}]")
    }

    /// A path whose last segment binds an item inside a type (a variant, an associated function or
    /// constant) is a door of that type. When the base of the path is an alias, a re-export or a `use`
    /// rename, its written name is not the name of the type: write the entry of the type itself, so
    /// that the type is named as it is when the path writes it directly (AD-2260 rule 1). The bare name
    /// of an alias, in a type position, stays a door of the alias item.
    ///
    /// Preserve the consumer's written re-export facade when walking local `type` aliases and `use`
    /// renames so `pub use provider::PublicEnum as Status; type Local = Status; Local::Variant`
    /// resolves through `provider:PublicEnum` instead of bypassing to a private defining submodule.
    pub(super) fn type_item(
        &mut self,
        source: DefId,
        span: Span,
        base: &rustc_hir::Ty<'_>,
        types: &ty::TypeckResults<'_>,
        variant: Option<DefId>,
    ) {
        let Some(adt) = types
            .node_type_opt(base.hir_id)
            .and_then(|written| written.ty_adt_def())
        else {
            return;
        };
        let def = adt.did();
        let name = self.tcx.item_name(def);
        let written = match base.kind {
            TyKind::Path(QPath::Resolved(_, path)) => path.segments.last(),
            _ => None,
        };
        let route = self.written_type_route(base, def);
        if let Some(variant) = variant {
            let anchor = written.map_or(span, |last| last.ident.span);
            if let Some((source, span)) = self.site_origin(source, anchor) {
                self.entry(
                    source,
                    span,
                    route,
                    def,
                    false,
                    Some(self.tcx.item_name(variant)),
                );
            }
            // A foreign type alias proves a nominal dependency, but has no local RHS route.
            if !matches!(base.kind, TyKind::Path(QPath::Resolved(_, path))
                if matches!(path.res, Res::Def(DefKind::TyAlias, alias) if !alias.is_local()))
            {
                return;
            }
        }
        if written.is_some_and(|last| last.ident.name == name) {
            return;
        }
        let (provider, route_name) = route.unwrap_or_else(|| (self.tcx.parent(def), name));
        if self.tcx.def_kind(provider) != DefKind::Mod {
            return;
        }
        self.entry(source, span, Some((provider, route_name)), def, false, None);
    }

    /// Deterministically trace the consumer's written re-export route through local `type` aliases
    /// and `use` renames to the published module and name for `def`.
    pub(super) fn written_type_route(
        &self,
        base: &rustc_hir::Ty<'_>,
        def: DefId,
    ) -> Option<(DefId, Symbol)> {
        let mut cur_ty: &rustc_hir::Ty<'_> = base;
        let mut seen: HashSet<LocalDefId> = HashSet::new();
        loop {
            let TyKind::Path(QPath::Resolved(None, path)) = cur_ty.kind else {
                return None;
            };
            match path.res {
                Res::Def(DefKind::TyAlias, alias_def) => {
                    let local_id = alias_def.as_local()?;
                    if !seen.insert(local_id) {
                        return None;
                    }
                    let Node::Item(Item {
                        kind: ItemKind::TyAlias(_, _, rhs_ty),
                        ..
                    }) = self.tcx.hir_node_by_def_id(local_id)
                    else {
                        return None;
                    };
                    cur_ty = rhs_ty;
                }
                Res::Def(DefKind::Enum | DefKind::Struct | DefKind::Union, target_def)
                    if target_def == def =>
                {
                    return self.enum_path_route(path.segments, def);
                }
                _ => return None,
            }
        }
    }

    pub(super) fn enum_path_route(
        &self,
        segments: &[PathSegment<'_>],
        def: DefId,
    ) -> Option<(DefId, Symbol)> {
        let (last, prefix) = segments.split_last()?;
        if let Some(module) = prefix.iter().rev().find_map(|segment| match segment.res {
            Res::Def(DefKind::Mod, module) => Some(module),
            _ => None,
        }) {
            let name = last.ident.name;
            if let (Some(module), false) = (module.as_local(), def.is_local()) {
                let scope = self.tcx.local_def_id_to_hir_id(module);
                return self.enum_routes.get(&(scope, name, def)).copied().flatten();
            }
            return Some((module, name));
        }
        self.enum_route(last.hir_id, last.ident.name, def)
    }

    pub(super) fn record_enum_route_direct(
        &mut self,
        id: LocalDefId,
        path: &rustc_hir::UsePath<'_>,
        kind: UseKind<'_>,
    ) {
        let Some(res) = path.res.iter().flatten().next() else {
            return;
        };
        let Some((last, prefix)) = path.segments.split_last() else {
            return;
        };
        // The scope iterator always ends with the enclosing module, even outside a block.
        let scope = self.enum_scopes(last.hir_id).next().unwrap();
        if let (UseKind::Glob, Res::Def(DefKind::Mod, module)) = (kind, *res) {
            let Some(names) = self.tcx.resolutions(()).glob_map.get(&id) else {
                return;
            };
            for child in module_children(self.tcx, module) {
                let name = child.ident.name;
                if let Res::Def(DefKind::Enum, def) = child.res {
                    if names.contains(&name) {
                        let route = Some((module, name));
                        self.enum_routes
                            .entry((scope, name, def))
                            .and_modify(|old| *old = old.filter(|_| *old == route))
                            .or_insert(route);
                    }
                }
            }
            return;
        }
        let (
            UseKind::Single(alias),
            Res::Def(DefKind::Enum | DefKind::Struct | DefKind::Union | DefKind::TyAlias, def),
        ) = (kind, *res)
        else {
            return;
        };
        let Some(module) = prefix.iter().rev().find_map(|segment| match segment.res {
            Res::Def(DefKind::Mod, module) => Some(module),
            _ => None,
        }) else {
            return;
        };
        let route = Some((module, last.ident.name));
        self.enum_routes.insert((scope, alias.name, def), route);
    }

    pub(super) fn enum_route(
        &self,
        at: HirId,
        name: Symbol,
        enumeration: DefId,
    ) -> Option<(DefId, Symbol)> {
        self.enum_scopes(at)
            .find_map(|scope| self.enum_routes.get(&(scope, name, enumeration)).copied())
            .flatten()
    }

    fn enum_scopes(&self, at: HirId) -> impl Iterator<Item = HirId> + use<'tcx> {
        let module = module_of(self.tcx, at.owner.def_id.to_def_id()).expect_local();
        let module = self.tcx.local_def_id_to_hir_id(module);
        self.tcx
            .hir_parent_iter(at)
            .take_while(move |(id, _)| *id != module)
            .filter_map(|(id, node)| matches!(node, Node::Block(_)).then_some(id))
            .chain(std::iter::once(module))
    }

    pub(super) fn bindings(&mut self, module: DefId, span: Span) {
        let id = self.state.names.def(self.tcx, module);
        let key = self.identity(module);
        let source = crate::items::span_file(self.tcx, self.state, span);
        let children = self.tcx.module_children_local(module.expect_local());
        let mut bindings = Vec::new();
        for child in children {
            let Res::Def(_, def) = child.res else {
                continue;
            };
            let name = self.state.names.text(child.ident.name.as_str());
            let identity = self.identity(self.nominal(def));
            let item = match self.tcx.def_kind(def) {
                DefKind::Ctor(..) => self.tcx.parent(def),
                _ => def,
            };
            let original = self.identity(item);
            let exposed = !matches!(child.vis, ty::Visibility::Restricted(scope) if scope.to_def_id() == module);
            let reexport =
                matches!(child.vis, ty::Visibility::Public) && !child.reexport_chain.is_empty();
            let declaration = if reexport && crate::body::inside(self.state, self.tcx, def) {
                self.tcx
                    .def_ident_span(item)
                    .and_then(|span| self.type_location(span))
                    .map(|at| format!("[{},{}]", self.signature_module(item), at))
            } else {
                None
            };
            let location = declaration.as_deref().unwrap_or("null");
            bindings.push(format!(
                "[{name},{identity},{exposed},{original},{reexport},{location}]"
            ));
        }
        for def in self.macro_bindings.remove(&module).unwrap_or_default() {
            let name = self.state.names.text(self.tcx.item_name(def).as_str());
            let identity = self.identity(def);
            bindings.push(format!("[{name},{identity},false,{identity},false,null]"));
        }
        self.lines.push(format!(
            "{{\"k\":\"door_bindings\",\"m\":{id},\"key\":{key},\"file\":{source},\"bindings\":[{}]}}",
            bindings.join(",")
        ));
    }
}
