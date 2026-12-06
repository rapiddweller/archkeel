// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Walk the compiler's written items and bodies.

use std::collections::HashSet;

use rustc_hir::attrs::CrateType;
use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::{DefId, CRATE_DEF_ID};
use rustc_hir::intravisit::{self, Visitor};
use rustc_hir::{
    AmbigArg, AssocItemConstraintKind, Body, Expr, FnDecl, FnRetTy, ForeignItem, ForeignItemKind,
    GenericArg, GenericArgsParentheses, GenericBound, HirId, ImplItem, ImplItemKind, Item,
    ItemKind, Node, Path, PredicateOrigin, QPath, Term, TraitItem, TraitItemKind, Ty, TyKind,
    UseKind, WherePredicateKind,
};
use rustc_middle::hir::nested_filter::OnlyBodies;
use rustc_middle::ty::{self, TyCtxt};
use rustc_span::{kw, sym, FileName, Span};

use super::{module_of, Cause, Written};
use crate::{body, items, json, names};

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

    fn signature_types(&mut self, owner: DefId, sig: &FnDecl<'_>) {
        if self.tcx.def_span(owner).from_expansion() || body::derived(self.tcx, owner) {
            return;
        }
        let module = self.signature_module(owner);
        for ty in sig.inputs {
            self.signature_type(&module, ty, false);
        }
        if let FnRetTy::Return(ty) = sig.output {
            self.signature_type(&module, ty, true);
        }
    }

    fn signature_module(&self, definition: DefId) -> String {
        let module = module_of(self.tcx, definition);
        json::text(&self.state.names.scoped_path(self.tcx, module))
    }

    fn signature_type(&mut self, module: &str, ty: &Ty<'_>, returns: bool) {
        let Some(site) = self.type_location(ty.span) else {
            return;
        };
        let Some(shape) = self.signature_shape(ty, ty.span, 0) else {
            return;
        };
        let error = match ty.kind {
            TyKind::Path(QPath::Resolved(None, path))
                if returns
                    && matches!(path.res, Res::Def(_, def)
                    if self.tcx.is_diagnostic_item(sym::Result, def)) =>
            {
                r#","error_index":1"#
            }
            _ => "",
        };
        self.lines.push(format!(
            r#"{{"k":"signature_type","module":{module},"at":{site},"type":{shape}{error}}}"#
        ));
    }

    fn signature_shape(&mut self, ty: &Ty<'_>, written: Span, depth: usize) -> Option<String> {
        let sm = self.tcx.sess.source_map();
        if ty.span.from_expansion() || !written.contains(ty.span) {
            return None;
        }
        let text = sm.span_to_snippet(written).ok()?;
        if text.is_empty() || text.len() > 4096 {
            return None;
        }
        let text = json::text(&text);
        if depth == 24 {
            return Some(unproven(&text, "unsupported_form"));
        }
        match ty.kind {
            TyKind::Ref(_, inner) => self.signature_shape(inner.ty, written, depth + 1),
            TyKind::Slice(inner) => self.signature_shape(inner, written, depth + 1),
            TyKind::Path(QPath::Resolved(None, path)) => {
                // `impl Trait` in an argument position is an anonymous type parameter.
                if let Res::Def(DefKind::TyParam, param) = path.res {
                    if let Some(bounds) = self.impl_trait_bounds(param) {
                        return self.signature_opaque(bounds, &text, depth);
                    }
                }
                self.signature_path(path, ty.span, &text, depth)
            }
            TyKind::Never => Some(named(&text, r#"{"binding":"builtin","target":"!"}"#)),
            TyKind::OpaqueDef(opaque) => self.signature_opaque(opaque.bounds, &text, depth),
            // `Self::Item`, `T::Output` and `<T as Trait>::Output`: the compiler resolves them per use.
            TyKind::Path(QPath::Resolved(Some(_), _) | QPath::TypeRelative(..)) => {
                Some(unproven(&text, "associated_type"))
            }
            _ => Some(unproven(&text, "unsupported_form")),
        }
    }

    fn signature_path(
        &mut self,
        path: &Path<'_>,
        span: Span,
        text: &str,
        depth: usize,
    ) -> Option<String> {
        let binding = self.signature_binding(path.res);
        let last = path.segments.last()?;
        let Some(args) = last
            .args
            .filter(|args| !args.span_ext.is_empty() && !args.span_ext.is_dummy())
        else {
            return Some(named(text, &binding));
        };
        if args.parenthesized != GenericArgsParentheses::No || !span.contains(args.span_ext) {
            return Some(unproven(text, "unsupported_form"));
        }
        let sm = self.tcx.sess.source_map();
        let head = sm
            .span_to_snippet(span.with_hi(last.ident.span.hi()))
            .ok()?;
        let head = named(&json::text(&head), &binding);
        let args = args.args.iter().filter_map(|arg| match arg {
            GenericArg::Type(ty) => Some(ty.as_unambig_ty()),
            _ => None,
        });
        let args = args
            .map(|arg| {
                self.signature_shape(arg, arg.span, depth + 1).or_else(|| {
                    let text = sm.span_to_snippet(arg.span.source_callsite()).ok()?;
                    Some(unproven(&json::text(&text), "unsupported_form"))
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(format!(
            r#"{{"text":{text},"head":{head},"args":[{}]}}"#,
            args.join(",")
        ))
    }

    /// `impl Trait<A, Assoc = B>` in an argument or return position: the trait is the head, and the
    /// written type arguments and the types of the equality constraints are the children, so that
    /// each linked type inside stays reachable. A bound list with more than one trait is not read.
    fn signature_opaque(
        &mut self,
        bounds: &[GenericBound<'_>],
        text: &str,
        depth: usize,
    ) -> Option<String> {
        let mut traits = bounds.iter().filter_map(|bound| match bound {
            GenericBound::Trait(poly) => Some(poly),
            _ => None,
        });
        let (Some(poly), None) = (traits.next(), traits.next()) else {
            return Some(unproven(text, "unsupported_form"));
        };
        let path = poly.trait_ref.path;
        let last = path.segments.last()?;
        let sm = self.tcx.sess.source_map();
        let head = sm
            .span_to_snippet(path.span.with_hi(last.ident.span.hi()))
            .ok()?;
        let binding = self.signature_binding(path.res);
        let head = named(&json::text(&head), &binding);
        let mut children: Vec<&Ty<'_>> = Vec::new();
        if let Some(args) = last.args {
            children.extend(args.args.iter().filter_map(|arg| match arg {
                GenericArg::Type(ty) => Some(ty.as_unambig_ty()),
                _ => None,
            }));
            children.extend(args.constraints.iter().filter_map(
                |constraint| match constraint.kind {
                    AssocItemConstraintKind::Equality { term: Term::Ty(ty) } => Some(ty),
                    _ => None,
                },
            ));
        }
        let children = children
            .into_iter()
            .map(|child| {
                self.signature_shape(child, child.span, depth + 1)
                    .or_else(|| {
                        let text = sm.span_to_snippet(child.span.source_callsite()).ok()?;
                        Some(unproven(&json::text(&text), "unsupported_form"))
                    })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(format!(
            r#"{{"text":{text},"head":{head},"args":[{}]}}"#,
            children.join(",")
        ))
    }

    /// `Self` inside an impl names the implementing type: link it like a written name.
    fn signature_self_binding(&mut self, implementation: DefId) -> String {
        let env = ty::TypingEnv::post_analysis(self.tcx, implementation);
        let target = self.tcx.type_of(implementation).instantiate_identity();
        match self
            .tcx
            .try_normalize_erasing_regions(env, target)
            .map(|ty| *ty.kind())
        {
            Ok(ty::Adt(adt, _)) => {
                let def = adt.did();
                self.signature_binding(Res::Def(self.tcx.def_kind(def), def))
            }
            _ => r#"{"binding":"unproven","cause":"unsupported_form"}"#.to_owned(),
        }
    }

    fn signature_binding(&mut self, res: Res) -> String {
        match res {
            Res::PrimTy(ty) => format!(
                r#"{{"binding":"builtin","target":{}}}"#,
                json::text(ty.name_str())
            ),
            Res::Def(DefKind::TyParam, _) => {
                r#"{"binding":"unproven","cause":"generic_parameter"}"#.to_owned()
            }
            Res::SelfTyParam { .. } => r#"{"binding":"unproven","cause":"trait_self"}"#.to_owned(),
            Res::SelfTyAlias { alias_to, .. } => self.signature_self_binding(alias_to),
            Res::Def(
                DefKind::Struct
                | DefKind::Enum
                | DefKind::Union
                | DefKind::Trait
                | DefKind::TyAlias,
                def,
            ) => {
                if !body::inside(self.state, self.tcx, def) {
                    let target = json::text(&names::path(self.tcx, def));
                    return format!(r#"{{"binding":"imported","target":{target}}}"#);
                }
                let location = self
                    .tcx
                    .def_ident_span(def)
                    .and_then(|span| self.type_location(span));
                match location {
                    Some(at) => {
                        let module = self.signature_module(def);
                        format!(r#"{{"binding":"source","module":{module},"at":{at}}}"#)
                    }
                    None => r#"{"binding":"unproven","cause":"missing_definition"}"#.to_owned(),
                }
            }
            _ => r#"{"binding":"unproven","cause":"unsupported_form"}"#.to_owned(),
        }
    }

    fn type_location(&self, span: Span) -> Option<String> {
        if span.is_dummy() || span.from_expansion() {
            return None;
        }
        let sm = self.tcx.sess.source_map();
        let (start, end) = (sm.lookup_char_pos(span.lo()), sm.lookup_char_pos(span.hi()));
        if start.line == 0
            || start.file.name != end.file.name
            || !matches!(start.file.name, FileName::Real(_))
        {
            return None;
        }
        let file = items::absolute(&start.file.name.prefer_local_unconditionally().to_string());
        let file = json::text(file.strip_prefix(&self.state.root)?);
        Some(format!("[{file},{},{}]", start.line, start.col.0))
    }
}

impl<'tcx> Written<'_, 'tcx> {
    /// The bounds of an argument-position `impl Trait`, which the compiler lowers to a synthetic type parameter.
    fn impl_trait_bounds(&self, param: DefId) -> Option<&'tcx [GenericBound<'tcx>]> {
        let owner = self.tcx.hir_ty_param_owner(param.as_local()?);
        let generics = self.tcx.hir_get_generics(owner)?;
        generics
            .predicates
            .iter()
            .find_map(|predicate| match predicate.kind {
                WherePredicateKind::BoundPredicate(bound)
                    if bound.origin == PredicateOrigin::ImplTrait
                        && bound.is_param_bound(param) =>
                {
                    Some(bound.bounds)
                }
                _ => None,
            })
    }
}

fn named(text: &str, binding: &str) -> String {
    format!(r#"{{"text":{text},"binding":{binding}}}"#)
}

fn unproven(text: &str, cause: &str) -> String {
    named(
        text,
        &format!(r#"{{"binding":"unproven","cause":"{cause}"}}"#),
    )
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
                // A generated path can still own an anonymous const body.
                intravisit::walk_qpath(self, path, at);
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
        self.handover(expr);
        intravisit::walk_expr(self, expr);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::State;

    struct Signatures {
        root: String,
        rows: Vec<String>,
    }

    impl rustc_driver::Callbacks for Signatures {
        fn after_analysis<'tcx>(
            &mut self,
            _: &rustc_interface::interface::Compiler,
            tcx: TyCtxt<'tcx>,
        ) -> rustc_driver::Compilation {
            let mut state = State::new(self.root.clone(), self.root.clone());
            super::super::write(tcx, &mut state, &mut self.rows, false);
            rustc_driver::Compilation::Stop
        }
    }

    #[test]
    fn compiler_reads_signature_paths_and_the_standard_result() {
        let directory = std::env::temp_dir().join(format!("ak-signatures-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let directory = directory.canonicalize().unwrap();
        let file = directory.join("signatures.rs");
        std::fs::write(
            &file,
            "\
pub struct Outcome;
pub fn collect<F>(_: &Outcome, _: F) -> Vec<Outcome> { Vec::new() }
pub trait Service { fn get() -> std::result::Result<Outcome, String>; }
pub enum Result<T, E> { Ok(T), Err(E) }
pub fn custom() -> Result<Outcome, String> { Result::Ok(Outcome) }
",
        )
        .unwrap();
        let sysroot = std::process::Command::new("rustc")
            .args(["--print", "sysroot"])
            .output()
            .unwrap();
        assert!(sysroot.status.success());
        let sysroot = String::from_utf8(sysroot.stdout).unwrap();
        let mut output = Signatures {
            root: format!("{}/", directory.display()),
            rows: Vec::new(),
        };
        rustc_driver::run_compiler(
            &[
                "rustc".to_owned(),
                file.display().to_string(),
                "--crate-type=lib".to_owned(),
                format!("--sysroot={}", sysroot.trim()),
            ],
            &mut output,
        );
        let row = |text: &str| {
            output
                .rows
                .iter()
                .find(|row| row.contains("\"k\":\"signature_type\"") && row.contains(text))
                .unwrap_or_else(|| panic!("no signature type for {text}"))
        };
        assert!(row("\"text\":\"&Outcome\"").contains("\"binding\":\"source\""));
        assert!(row("\"text\":\"Vec<Outcome>\"").contains("\"binding\":\"source\""));
        assert!(row("\"text\":\"F\"").contains("\"cause\":\"hidden\""));
        let standard = row("\"text\":\"std::result::Result<Outcome, String>\"");
        assert!(standard.contains("\"error_index\":1"));
        assert!(
            standard.contains("\"target\":\"alloc::string::String\""),
            "{standard}"
        );
        assert!(!row("\"text\":\"Result<Outcome, String>\"").contains("\"error_index\":1"));
    }
}
