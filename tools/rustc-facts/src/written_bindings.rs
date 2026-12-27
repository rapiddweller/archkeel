// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The compiler's module bindings for written doors.

use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::{CrateNum, DefId, LocalDefId};
use rustc_hir::{Item, ItemKind, Node, Path, QPath, TyKind, UseKind};
use rustc_metadata::creader::CStore;
use rustc_middle::ty::{self, TyCtxt};
use rustc_span::{Span, Symbol};
use std::collections::HashSet;

use super::{module_of, Cause, Written};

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
    pub(super) fn entry(
        &mut self,
        source: DefId,
        span: Span,
        (provider, name): (DefId, Symbol),
        def: DefId,
        prefix: bool,
        member: Option<Symbol>,
    ) {
        if !crate::body::inside(self.state, self.tcx, provider)
            || module_of(self.tcx, source) == provider
        {
            return;
        }
        let key = self.identity(self.nominal(def));
        let (module, file) = self.module_ref(provider);
        let origin = self.reexport_origin(provider, name, def);
        let name = self.state.names.text(name.as_str());
        let member = member.map_or_else(String::new, |member| {
            format!(",{}", self.state.names.text(member.as_str()))
        });
        self.site(
            source,
            span,
            &format!("[0,{module},{file},{name},{key},{prefix},{origin}{member}]"),
        );
    }

    pub(super) fn variant_entry(
        &mut self,
        source: DefId,
        span: Span,
        variant: DefId,
        route: Option<(DefId, Symbol)>,
    ) {
        let owner = self.tcx.parent(variant);
        if !crate::body::inside(self.state, self.tcx, owner) {
            return;
        }
        let Some(route) = route else {
            self.unresolved(source, span, Cause::UnresolvedBinding);
            return;
        };
        self.entry(
            source,
            span,
            route,
            owner,
            false,
            Some(self.tcx.item_name(variant)),
        );
    }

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
            if let Some(names) = self.tcx.resolutions(()).glob_map.get(&declaration) {
                let route = self.enum_path_route(source, path, *enumeration);
                for variant in self.tcx.adt_def(*enumeration).variants().iter() {
                    if names.contains(&variant.name) {
                        self.variant_entry(source, span, variant.def_id, route);
                    }
                }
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
        let imported = |child: &rustc_middle::middle::resolve::ModChild| {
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
                self.entry(source, span, (*module, child.ident.name), def, false, None);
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

impl Written<'_, '_> {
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
            TyKind::Path(QPath::Resolved(_, path)) => path.segments.last().map(|s| s.ident.name),
            _ => None,
        };
        if written == Some(name) {
            return;
        }
        let (provider, route_name) = self
            .written_type_route(source, base, def)
            .unwrap_or_else(|| (self.tcx.parent(def), name));
        if self.tcx.def_kind(provider) != DefKind::Mod {
            return;
        }
        self.entry(source, span, (provider, route_name), def, false, None);
    }

    /// Deterministically trace the consumer's written re-export route through local `type` aliases
    /// and `use` renames to the published module and name for `def`.
    pub(super) fn written_type_route(
        &self,
        source: DefId,
        base: &rustc_hir::Ty<'_>,
        def: DefId,
    ) -> Option<(DefId, Symbol)> {
        let mut cur_scope = source;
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
                    cur_scope = alias_def;
                    cur_ty = rhs_ty;
                }
                Res::Def(DefKind::Enum | DefKind::Struct | DefKind::Union, target_def)
                    if target_def == def =>
                {
                    return self.enum_path_route(cur_scope, path, def);
                }
                _ => return None,
            }
        }
    }

    fn enum_path_route<R>(
        &self,
        cur_scope: DefId,
        path: &Path<'_, R>,
        def: DefId,
    ) -> Option<(DefId, Symbol)> {
        let (last, prefix) = path.segments.split_last()?;
        if let Some(module) = prefix.iter().rev().find_map(|segment| match segment.res {
            Res::Def(DefKind::Mod, module) => Some(module),
            _ => None,
        }) {
            return Some((module, last.ident.name));
        }
        if let Some(route) = self.enum_route(cur_scope, last.ident.name, def) {
            return Some(route);
        }
        let def_mod = module_of(self.tcx, def);
        (def_mod == module_of(self.tcx, cur_scope)).then_some((def_mod, last.ident.name))
    }

    pub(super) fn record_enum_route<R>(
        &mut self,
        source: DefId,
        path: &Path<'_, R>,
        alias: Symbol,
        resolutions: &[Res],
    ) {
        let Some((last, _)) = path.segments.split_last() else {
            return;
        };
        if self.origin(source, last.ident.span).is_none() {
            return;
        }
        self.record_enum_route_direct(source, path, alias, resolutions);
    }

    pub(super) fn record_enum_route_direct<R>(
        &mut self,
        source: DefId,
        path: &Path<'_, R>,
        alias: Symbol,
        resolutions: &[Res],
    ) {
        let Some(enumeration) = resolutions.iter().find_map(|res| match res {
            Res::Def(DefKind::Enum | DefKind::Struct | DefKind::Union | DefKind::TyAlias, def) => {
                Some(def)
            }
            _ => None,
        }) else {
            return;
        };
        let Some((last, prefix)) = path.segments.split_last() else {
            return;
        };
        let Some(module) = prefix.iter().rev().find_map(|segment| match segment.res {
            Res::Def(DefKind::Mod, module) => Some(module),
            _ => None,
        }) else {
            return;
        };
        let scope = self.tcx.parent(source);
        let route = (self.tcx.def_kind(scope) == DefKind::Mod).then_some((module, last.ident.name));
        self.enum_routes.insert((scope, alias, *enumeration), route);
    }

    pub(super) fn enum_route(
        &self,
        source: DefId,
        name: Symbol,
        enumeration: DefId,
    ) -> Option<(DefId, Symbol)> {
        let mut scope = source;
        loop {
            if let Some(route) = self.enum_routes.get(&(scope, name, enumeration)) {
                return *route;
            }
            // A child module does not inherit the parent's imports, even for the same DefId.
            if self.tcx.def_kind(scope) == DefKind::Mod {
                return None;
            }
            scope = self.tcx.opt_parent(scope)?;
        }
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
