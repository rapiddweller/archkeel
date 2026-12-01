// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The compiler's module bindings for written doors.

use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::DefId;
use rustc_hir::Path;
use rustc_middle::ty;
use rustc_span::{Span, Symbol};

use super::Written;

impl Written<'_, '_> {
    pub(super) fn record_enum_route<R>(
        &mut self,
        source: DefId,
        path: &Path<'_, R>,
        alias: Symbol,
        resolutions: &[Res],
    ) {
        let Some(Res::Def(DefKind::Enum, enumeration)) = resolutions.first() else {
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
