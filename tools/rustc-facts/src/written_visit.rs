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
use rustc_middle::ty::{self, TyCtxt};
use rustc_span::{kw, Span};
use rustc_structures::CrateType;

use super::macros::Found;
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
        let owner = item.owner_id.def_id.to_def_id();
        if let TraitItemKind::Fn(sig, _) = item.kind {
            self.signature_types(owner, sig.decl);
        } else if let TraitItemKind::Const(ty, _) = item.kind {
            self.signature_type(&self.signature_module(owner), item.ident.span, ty, false);
        }
        intravisit::walk_trait_item(self, item);
        self.visited_items.insert(item.owner_id.def_id);
    }

    fn visit_impl_item(&mut self, item: &'tcx ImplItem<'tcx>) {
        let owner = item.owner_id.def_id.to_def_id();
        if let ImplItemKind::Fn(sig, _) = item.kind {
            self.signature_types(owner, sig.decl);
        } else if let ImplItemKind::Const(ty, _) = item.kind {
            self.signature_type(&self.signature_module(owner), item.ident.span, ty, false);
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
        self.found(item.span, Found::Language);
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
            ItemKind::Struct(_, _, rustc_hir::VariantData::Struct { fields, .. }) => {
                let module = self.signature_module(source);
                for field in fields {
                    self.signature_type(&module, field.ident.span, field.ty, false);
                }
            }
            ItemKind::Enum(_, _, variants) => {
                let module = self.signature_module(source);
                for field in variants.variants.iter().flat_map(|v| v.data.fields()) {
                    self.signature_type(&module, field.ty.span, field.ty, false);
                }
            }
            ItemKind::Const(ident, _, ty, _) | ItemKind::Static(_, ident, ty, _) => {
                self.signature_type(&self.signature_module(source), ident.span, ty, false);
            }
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
                        if let Some((author, span)) = self.site_origin(source, path.span) {
                            let public = self.tcx.parent(source) == CRATE_DEF_ID.to_def_id()
                                && self.tcx.visibility(source).is_public()
                                && self
                                    .tcx
                                    .crate_types()
                                    .iter()
                                    .any(|kind| *kind != CrateType::Executable);
                            match kind {
                                UseKind::Glob => {
                                    self.glob(author, id, span, path, &resolutions);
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
                                                self.publication(author, span, child.ident.name);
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
            if self.derived(source, segment.ident.span) {
                // A generated path can still own an anonymous const body.
                intravisit::walk_qpath(self, path, at);
                return;
            }
            let origin = self.site_origin(source, segment.ident.span);
            if let Some((source, span)) = origin {
                if let Some(types) = self.typeck(at) {
                    match types.qpath_res(path, at) {
                        Res::Def(DefKind::AssocFn | DefKind::AssocConst, def) => {
                            // A `for` in a macro names its callee without own type arguments.
                            let args = match types.node_type_opt(at).map(|ty| *ty.kind()) {
                                Some(ty::FnDef(_, args)) => args.no_bound_vars(),
                                _ => None,
                            };
                            self.bound_operation(
                                source,
                                span,
                                at,
                                def,
                                args.unwrap_or_else(|| types.node_args(at)),
                                // The body of a macro named the trait. The caller wrote no path to a door.
                                implicit_owner || span != segment.ident.span,
                            );
                            if let Some(base) = base {
                                self.type_item(source, span, base, types);
                            }
                        }
                        Res::Def(DefKind::Variant | DefKind::Ctor(CtorOf::Variant, _), def) => {
                            if let Some(base) = base {
                                let variant = self.nominal(def);
                                let route =
                                    self.written_type_route(source, base, self.tcx.parent(variant));
                                self.variant_entry(source, span, variant, route, false);
                            }
                        }
                        Res::Err => self.unresolved(source, span, Cause::UnresolvedBinding),
                        _ => {}
                    }
                } else if segment.res == Res::Err {
                    self.unresolved(source, span, Cause::NoTypeck);
                }
            }
        }
        intravisit::walk_qpath(self, path, at);
    }

    fn visit_pat(&mut self, pat: &'tcx rustc_hir::Pat<'tcx>) {
        self.read_pattern(pat);
        intravisit::walk_pat(self, pat);
    }

    fn visit_stmt(&mut self, statement: &'tcx rustc_hir::Stmt<'tcx>) {
        self.read_statement(statement);
        intravisit::walk_stmt(self, statement);
    }

    fn visit_ty(&mut self, ty: &'tcx rustc_hir::Ty<'tcx, AmbigArg>) {
        self.type_path(ty.as_unambig_ty());
        intravisit::walk_ty(self, ty);
    }

    fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
        self.read_expression(expr);
        self.handover(expr);
        intravisit::walk_expr(self, expr);
    }
}
