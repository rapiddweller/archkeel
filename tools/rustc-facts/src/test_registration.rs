// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind the generated libtest registry to written tests before their reach joins the unit (AD-2010).

use rustc_hir::def::{CtorKind, CtorOf, DefKind, Res};
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_hir::{find_attr, Expr, ExprKind, QPath, StmtKind, StructTailExpr};
use rustc_middle::ty::TyCtxt;
use rustc_span::hygiene::{AstPass, ExpnKind, MacroKind};
use rustc_span::{sym, FileName, Span};
use std::collections::HashSet;

pub(crate) struct Registration {
    pub(crate) descriptor: LocalDefId,
    pub(crate) wrapper: LocalDefId,
    pub(crate) test: LocalDefId,
    pub(crate) attribute: Span,
}

pub(crate) struct Registry {
    pub(crate) main: LocalDefId,
    pub(crate) tests: Vec<Registration>,
    bodies: HashSet<LocalDefId>,
}

impl Registry {
    pub(crate) fn owns(&self, body: LocalDefId) -> bool {
        self.bodies.contains(&body)
    }
}

fn path(expr: &Expr<'_>) -> Option<DefId> {
    let ExprKind::Path(QPath::Resolved(None, path)) = expr.kind else {
        return None;
    };
    let Res::Def(_, def) = path.res else {
        return None;
    };
    Some(def)
}

fn call<'hir>(expr: &'hir Expr<'hir>) -> Option<(DefId, &'hir [Expr<'hir>])> {
    let ExprKind::Call(function, args) = expr.peel_drop_temps().kind else {
        return None;
    };
    Some((path(function)?, args))
}

fn libtest(tcx: TyCtxt<'_>, def: DefId) -> bool {
    !def.is_local()
        && tcx.crate_name(def.krate) == sym::test
        && tcx
            .used_crate_source(def.krate)
            .paths()
            .any(|file| file.parent() == Some(tcx.sess.target_tlib_path.dir.as_path()))
}

fn descriptor<'hir>(tcx: TyCtxt<'hir>, id: LocalDefId, runner: DefId) -> Option<Registration> {
    let expansion = tcx.def_span(id).ctxt().outer_expn_data();
    if !matches!(tcx.def_kind(id), DefKind::Const { .. })
        || !matches!(expansion.kind, ExpnKind::Macro(MacroKind::Attr, sym::test))
        || !find_attr!(tcx, id.to_def_id(), RustcTestMarker(..))
        || !expansion
            .macro_def_id
            .is_some_and(|def| find_attr!(tcx, def, RustcBuiltinMacro { .. }))
    {
        return None;
    }
    let ExprKind::Struct(_, fields, StructTailExpr::None) = tcx.hir_body_owned_by(id).value.kind
    else {
        return None;
    };
    let mut calls = fields.iter().filter_map(|field| call(field.expr));
    let (constructor, [wrapper]) = calls.next()? else {
        return None;
    };
    if calls.next().is_some()
        || constructor.krate != runner.krate
        || tcx.def_kind(constructor) != DefKind::Ctor(CtorOf::Variant, CtorKind::Fn)
        || tcx.item_name(tcx.parent(constructor)).as_str() != "StaticTestFn"
    {
        return None;
    }
    let ExprKind::Closure(closure) = wrapper.kind else {
        return None;
    };
    let (assert_result, [test_call]) = call(tcx.hir_body(closure.body).value)? else {
        return None;
    };
    if assert_result.krate != runner.krate
        || tcx.item_name(assert_result).as_str() != "assert_test_result"
    {
        return None;
    }
    let (test, []) = call(test_call)? else {
        return None;
    };
    let test = test.as_local()?;
    let attribute = tcx.def_span(id).source_callsite();
    let test_span = tcx.def_span(test).source_callsite();
    if attribute.is_dummy() || test_span.is_dummy() {
        return None;
    }
    let source = tcx.sess.source_map();
    let file = source.lookup_source_file(attribute.lo());
    let test_file = source.lookup_source_file(test_span.lo());
    (matches!(tcx.def_kind(test), DefKind::Fn)
        && tcx.opt_local_parent(test) == tcx.opt_local_parent(id)
        && matches!(file.name, FileName::Real(_))
        && !file.is_imported()
        && file.start_pos == test_file.start_pos)
        .then_some(Registration {
            descriptor: id,
            wrapper: closure.def_id,
            test,
            attribute,
        })
}

/// A complete standard registry is one atomic match. A custom or unbound entry keeps the unit intact.
pub(crate) fn match_unit(tcx: TyCtxt<'_>) -> Option<Registry> {
    if find_attr!(
        tcx.hir_krate_attrs(),
        TestRunner(..) | ReexportTestHarnessMain(..)
    ) {
        return None;
    }
    let mut entries = tcx.hir_body_owners().filter(|id| {
        matches!(tcx.def_kind(*id), DefKind::Fn)
            && matches!(
                tcx.def_span(*id).ctxt().outer_expn_data().kind,
                ExpnKind::AstPass(AstPass::TestHarness)
            )
            && find_attr!(tcx, id.to_def_id(), RustcMain)
    });
    let main = entries.next()?;
    let ExprKind::Block(block, None) = tcx.hir_body_owned_by(main).value.kind else {
        return None;
    };
    let run = match (block.stmts, block.expr) {
        ([external], Some(run)) if matches!(external.kind, StmtKind::Item(_)) => run,
        _ => return None,
    };
    let (runner, [tests]) = call(run)? else {
        return None;
    };
    if entries.next().is_some()
        || !libtest(tcx, runner)
        || !matches!(
            tcx.item_name(runner).as_str(),
            "test_main_static" | "test_main_static_abort"
        )
    {
        return None;
    }
    let ExprKind::Array(tests) = tests.peel_borrows().kind else {
        return None;
    };
    let mut bodies = HashSet::from([main]);
    let mut items = HashSet::new();
    let mut registrations = Vec::with_capacity(tests.len());
    for reference in tests {
        let id = path(reference.peel_borrows())?.as_local()?;
        let registration = descriptor(tcx, id, runner)?;
        if !bodies.insert(id)
            || !bodies.insert(registration.wrapper)
            || !items.insert(registration.test)
        {
            return None;
        }
        registrations.push(registration);
    }
    Some(Registry {
        main,
        tests: registrations,
        bodies,
    })
}
