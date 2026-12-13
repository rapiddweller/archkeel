// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Walk the compiler's written items and bodies.

use std::collections::HashSet;

use rustc_hir::def::{CtorOf, DefKind, Res};
use rustc_hir::def_id::CRATE_DEF_ID;
use rustc_hir::intravisit::{self, Visitor};
use rustc_hir::{
    AmbigArg, Body, Expr, ForeignItem, ForeignItemKind, HirId, ImplItem, ImplItemKind, Item,
    ItemKind, Node, Path, QPath, TraitItem, TraitItemKind, TyKind, UseKind,
};
use rustc_middle::hir::nested_filter::OnlyBodies;
use rustc_middle::ty::TyCtxt;
use rustc_span::{kw, Span};
use rustc_structures::CrateType;

use super::{module_of, Cause, Written};

impl Written<'_, '_> {
    pub(super) fn check_coverage(&mut self) {
        let tcx = self.tcx;
        // A missed item can also own a missed body. Cite that definition once.
        let mut reported = HashSet::new();
        let missing: Vec<_> = tcx
            .hir_crate_items(())
            .definitions()
            .filter(|id| *id != CRATE_DEF_ID && !self.visited_items.contains(id))
            .chain(
                tcx.hir_body_owners()
                    .filter(|id| !self.visited_bodies.contains(id)),
            )
            .filter(|id| reported.insert(*id))
            .collect();
        for id in missing {
            let source = id.to_def_id();
            let span = tcx.def_span(source).source_callsite();
            self.unresolved(source, span, Cause::UnvisitedCompiledItem);
        }
    }
}

impl<'tcx> Visitor<'tcx> for Written<'_, 'tcx> {
    type NestedFilter = OnlyBodies;

    fn maybe_tcx(&mut self) -> TyCtxt<'tcx> {
        self.tcx
    }

    fn visit_body(&mut self, body: &Body<'tcx>) {
        let owner = self.tcx.hir_body_owner_def_id(body.id());
        intravisit::walk_body(self, body);
        self.visited_bodies.insert(owner);
    }

    fn visit_trait_item(&mut self, item: &'tcx TraitItem<'tcx>) {
        if let TraitItemKind::Fn(sig, _) = item.kind {
            self.signature_types(item.owner_id.def_id.to_def_id(), sig.decl);
        }
        intravisit::walk_trait_item(self, item);
        self.visited_items.insert(item.owner_id.def_id);
    }

    fn visit_impl_item(&mut self, item: &'tcx ImplItem<'tcx>) {
        if let ImplItemKind::Fn(sig, _) = item.kind {
            self.signature_types(item.owner_id.def_id.to_def_id(), sig.decl);
        }
        intravisit::walk_impl_item(self, item);
        self.visited_items.insert(item.owner_id.def_id);
    }

    fn visit_foreign_item(&mut self, item: &'tcx ForeignItem<'tcx>) {
        if let ForeignItemKind::Fn(sig, ..) = item.kind {
            self.signature_types(item.owner_id.def_id.to_def_id(), sig.decl);
        }
        intravisit::walk_foreign_item(self, item);
        self.visited_items.insert(item.owner_id.def_id);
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
            ItemKind::Fn { sig, .. } => self.signature_types(source, sig.decl),
            ItemKind::ExternCrate(..) => self.extern_crate(item),
            ItemKind::Use(tree) => {
                super::use_leaves(
                    tree,
                    item.owner_id.def_id,
                    &mut Vec::new(),
                    &mut |id, path, kind| {
                        self.visited_items.insert(id);
                        let resolutions: Vec<_> = path.res.iter().flatten().copied().collect();
                        if let UseKind::Single(ident) = kind {
                            self.record_enum_route(source, path, ident.name, &resolutions);
                        }
                        self.path(path, source, &resolutions, true);
                        if let Some(author) = self.origin(source, path.span) {
                            let public = self.tcx.parent(source) == CRATE_DEF_ID.to_def_id()
                                && self.tcx.visibility(source).is_public()
                                && self
                                    .tcx
                                    .crate_types()
                                    .iter()
                                    .any(|kind| *kind != CrateType::Executable);
                            match kind {
                                UseKind::Glob => {
                                    self.glob(author, id.to_def_id(), path.span, &resolutions);
                                    if public {
                                        let module = module_of(self.tcx, source).expect_local();
                                        for child in self.tcx.module_children_local(module) {
                                            if child.vis.is_public()
                                                && child
                                                    .reexport_chain
                                                    .first()
                                                    .and_then(|entry| entry.id())
                                                    == Some(id.to_def_id())
                                            {
                                                self.publication(
                                                    author,
                                                    path.span,
                                                    child.ident.name,
                                                );
                                            }
                                        }
                                    }
                                }
                                UseKind::Single(ident)
                                    if public && ident.name != kw::Underscore =>
                                {
                                    self.publication(author, ident.span, ident.name);
                                }
                                _ => {}
                            }
                        }
                    },
                );
                self.visited_items.insert(item.owner_id.def_id);
                return;
            }
            _ => {}
        }
        intravisit::walk_item(self, item);
        self.visited_items.insert(item.owner_id.def_id);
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
                Some((*segment, implicit_owner, Some(*base)))
            }
            QPath::Resolved(_, binding) if matches!(binding.res, Res::Def(DefKind::AssocFn, _)) => {
                binding
                    .segments
                    .last()
                    .map(|segment| (segment, false, None))
            }
            _ => None,
        };
        if let Some((segment, implicit_owner, base)) = associated {
            let source = at.owner.def_id.to_def_id();
            if crate::body::derived(self.tcx, source) {
                // A generated path can still own an anonymous const body.
                intravisit::walk_qpath(self, path, at);
                return;
            }
            if let Some(source) = self.origin(source, segment.ident.span) {
                if let Some(types) = self.typeck(at) {
                    match types.qpath_res(path, at) {
                        Res::Def(DefKind::AssocFn | DefKind::AssocConst, def) => {
                            self.bound_operation(
                                source,
                                segment.ident.span,
                                at,
                                def,
                                types.node_args(at),
                                implicit_owner,
                            );
                            if let Some(base) = base {
                                self.type_item(source, segment.ident.span, base, types);
                            }
                        }
                        Res::Def(DefKind::Variant | DefKind::Ctor(CtorOf::Variant, _), _) => {
                            if let Some(base) = base {
                                self.type_item(source, segment.ident.span, base, types);
                            }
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
        self.handover(expr);
        intravisit::walk_expr(self, expr);
    }
}
