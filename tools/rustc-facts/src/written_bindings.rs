// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The compiler's module bindings for written doors.

use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::{CrateNum, DefId};
use rustc_hir::{Item, Path, QPath, TyKind};
use rustc_metadata::creader::CStore;
use rustc_middle::ty;
use rustc_span::{Span, Symbol};

use super::Written;

impl<'tcx> Written<'_, 'tcx> {
    pub(super) fn external_head(&mut self, source: DefId, span: Span, name: Symbol, def: DefId) {
        // An imported module can bind to a different crate root. Its import owns that route.
        if self.extern_binding(name) == Some(def.krate) {
            self.external(source, span, def.krate, None);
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
        if let Some(author) = self.origin(item.owner_id.def_id.to_def_id(), item.span) {
            self.external(author, item.span, krate, None);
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
        let provider = self.tcx.parent(def);
        if written == Some(name) || self.tcx.def_kind(provider) != DefKind::Mod {
            return;
        }
        self.entry(source, span, provider, name, def, false);
    }

    pub(super) fn record_enum_route<R>(
        &mut self,
        source: DefId,
        path: &Path<'_, R>,
        alias: Symbol,
        resolutions: &[Res],
    ) {
        let Some(enumeration) = resolutions.iter().find_map(|res| match res {
            Res::Def(DefKind::Enum | DefKind::Struct, def) => Some(def),
            _ => None,
        }) else {
            return;
        };
        let Some((last, prefix)) = path.segments.split_last() else {
            return;
        };
        if self.origin(source, last.ident.span).is_none() {
            return;
        }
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
            let exposed = child.vis != ty::Visibility::Restricted(module);
            bindings.push(format!("[{name},{identity},{exposed}]"));
        }
        for def in self.macro_bindings.remove(&module).unwrap_or_default() {
            let name = self.state.names.text(self.tcx.item_name(def).as_str());
            let identity = self.identity(def);
            bindings.push(format!("[{name},{identity},false]"));
        }
        self.lines.push(format!(
            "{{\"k\":\"door_bindings\",\"m\":{id},\"key\":{key},\"file\":{source},\"bindings\":[{}]}}",
            bindings.join(",")
        ));
    }
}
