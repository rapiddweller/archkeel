// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written types of the signatures: their shapes and the bindings of their names.

use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::DefId;

use rustc_hir::{
    AssocItemConstraintKind, FnDecl, FnRetTy, GenericArg, GenericArgs, GenericArgsParentheses,
    GenericBound, Path, PredicateOrigin, QPath, Term, TraitBoundModifiers, Ty, TyKind,
    WherePredicateKind,
};

use rustc_middle::ty;
use rustc_span::{sym, FileName, Span};

use super::{module_of, Written};
use crate::{body, items, json, names};

impl Written<'_, '_> {
    pub(super) fn signature_types(&mut self, owner: DefId, sig: &FnDecl<'_>) {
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

    pub(super) fn signature_module(&self, definition: DefId) -> String {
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
        // Only the last segment can carry written arguments in a supported shape: an argument on an
        // earlier segment is a form that this builder does not state.
        if path
            .segments
            .iter()
            .rev()
            .skip(1)
            .any(|segment| segment.args.is_some_and(|args| !args.args.is_empty()))
        {
            return Some(unproven(text, "unsupported_form"));
        }
        let Some(args) = last
            .args
            .filter(|args| !args.span_ext.is_empty() && !args.span_ext.is_dummy())
        else {
            return Some(named(text, &binding));
        };
        // A closed list: type and lifetime arguments and nothing else. A const argument, an
        // inferred one or an associated-type constraint is not stated in part, the whole path is
        // unsupported (the default is unsupported).
        if args.parenthesized != GenericArgsParentheses::No
            || !span.contains(args.span_ext)
            || !plain_arguments(args)
        {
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
        // A closed list: ONE trait bound with no modifier (`?Sized`, `!`, `~const`) and no
        // higher-ranked parameter (`for<'a>`). A lifetime bound (`+ 'a`) or a second bound is a form
        // that this builder does not state: the whole type is unsupported.
        let [GenericBound::Trait(poly)] = bounds else {
            return Some(unproven(text, "unsupported_form"));
        };
        if poly.modifiers != TraitBoundModifiers::NONE || !poly.bound_generic_params.is_empty() {
            return Some(unproven(text, "unsupported_form"));
        }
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
            // An argument or a constraint that is no type (a const argument, a bound such as
            // `Item: Into<T>`) is not a child: the shape would drop what the source writes and read
            // as complete. The whole opaque type is then not supported, never partly stated.
            let only_types = args
                .args
                .iter()
                .all(|arg| matches!(arg, GenericArg::Type(_) | GenericArg::Lifetime(_)))
                && args.constraints.iter().all(|constraint| {
                    matches!(
                        constraint.kind,
                        AssocItemConstraintKind::Equality { term: Term::Ty(_) }
                    )
                });
            if !only_types {
                return Some(unproven(text, "unsupported_form"));
            }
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

    pub(super) fn type_location(&self, span: Span) -> Option<String> {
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
        file.strip_prefix(&self.state.root)?;
        let file = json::text(&items::relative(&self.state.root, &file));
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

/// Type and lifetime arguments, no constraint: the only generic arguments that a shape states.
fn plain_arguments(args: &GenericArgs<'_>) -> bool {
    args.constraints.is_empty()
        && args
            .args
            .iter()
            .all(|arg| matches!(arg, GenericArg::Type(_) | GenericArg::Lifetime(_)))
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

#[cfg(test)]
mod tests {
    use crate::state::State;
    use rustc_middle::ty::TyCtxt;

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
