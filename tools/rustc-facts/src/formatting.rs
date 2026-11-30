// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Formatter dispatch at a MIR argument or a derived Debug field (AD-1970).

use crate::{items, json, state::State};
use rustc_hir::def::Res;
use rustc_hir::def_id::DefId;
use rustc_hir::{ExprKind, PatKind, QPath};
use rustc_middle::mir::Location;
use rustc_middle::ty::{self, Ty, TyCtxt, TypeVisitableExt, Unnormalized};
use rustc_span::hygiene::{ExpnKind, MacroKind};
use rustc_span::{sym, FileName, Span, Symbol};
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
enum Kind {
    Argument,
    Field,
    Origin,
}

enum Stop<'tcx> {
    Erased(Ty<'tcx>),
    Unresolved(Ty<'tcx>),
    Unreviewed(Ty<'tcx>),
    Limit(Ty<'tcx>),
    OutsideFormatting(Ty<'tcx>),
}

impl Stop<'_> {
    fn reason(&self) -> (&'static str, Option<String>) {
        match self {
            Self::Erased(t) => ("erased", Some(t.to_string())),
            Self::Unresolved(t) => ("unresolved", Some(t.to_string())),
            Self::Unreviewed(t) => ("unreviewed", Some(t.to_string())),
            Self::Limit(t) => ("limit", Some(t.to_string())),
            Self::OutsideFormatting(t) => ("outside_formatting", Some(t.to_string())),
        }
    }
}

enum Input<'tcx> {
    Formatted(Unnormalized<'tcx, Ty<'tcx>>),
    OutsideFormatting(Ty<'tcx>),
}

pub(crate) struct Witness {
    kind: Kind,
    module: u32,
    owner: u32,
    file: u32,
    line: usize,
    col: usize,
    slot: Option<u32>,
    trait_id: u32,
    ty: Option<u32>,
    stop: Option<u32>,
    hop: Option<u32>,
    receivers: BTreeSet<u32>,
}

impl Witness {
    pub(crate) fn line(&self, unit: u32) -> String {
        let kind = match self.kind {
            Kind::Argument => "fmt_arg",
            Kind::Field => "fmt_field",
            Kind::Origin => "fmt_origin",
        };
        let opt = |id: Option<u32>| id.map_or_else(|| "null".to_owned(), |n| n.to_string());
        format!(
            "{{\"k\":\"{kind}\",\"unit\":{unit},\"m\":{},\"owner\":{},\"file\":{},\"line\":{},\"col\":{},\"slot\":{},\"tr\":{},\"ty\":{},\"stop\":{},\"hop\":{},\"receivers\":{}}}",
            self.module, self.owner, self.file, self.line, self.col, opt(self.slot),
            self.trait_id, opt(self.ty), opt(self.stop), opt(self.hop), json::ids(&self.receivers),
        )
    }
}

fn derived_debug(tcx: TyCtxt<'_>, imp: DefId) -> bool {
    let expn = tcx.def_span(imp).ctxt().outer_expn_data();
    let debug = tcx.get_diagnostic_item(sym::Debug);
    expn.kind == ExpnKind::Macro(MacroKind::Derive, sym::Debug)
        && expn
            .macro_def_id
            .zip(debug)
            .is_some_and(|(mac, tr)| mac.krate == tr.krate)
        && tcx.is_automatically_derived(imp)
}

fn literal_formatter(tcx: TyCtxt<'_>, method: DefId) -> bool {
    let Some(local) = method.as_local() else {
        return false;
    };
    let body = tcx.hir_body_owned_by(local);
    let [_, formatter] = body.params else {
        return false;
    };
    let PatKind::Binding(_, bound, _, None) = formatter.pat.kind else {
        return false;
    };
    let ExprKind::Block(block, None) = body.value.kind else {
        return false;
    };
    let Some(expr) = block.expr.filter(|_| block.stmts.is_empty()) else {
        return false;
    };
    let ExprKind::MethodCall(_, receiver, [argument], _) = expr.kind else {
        return false;
    };
    if !matches!(receiver.kind, ExprKind::Path(QPath::Resolved(None, path)) if path.res == Res::Local(bound))
        || !matches!(argument.kind, ExprKind::Lit(_))
    {
        return false;
    }
    let typeck = tcx.typeck(local);
    let Some(call) = typeck.type_dependent_def_id(expr.hir_id) else {
        return false;
    };
    let Some(imp) = tcx.inherent_impl_of_assoc(call) else {
        return false;
    };
    let ty = tcx.type_of(imp).instantiate_identity().skip_norm_wip();
    tcx.opt_item_name(call) == Some(sym::write_str)
        && ty
            .ty_adt_def()
            .is_some_and(|adt| tcx.is_diagnostic_item(sym::Formatter, adt.did()))
}

fn prove<'tcx>(
    tcx: TyCtxt<'tcx>,
    env: ty::TypingEnv<'tcx>,
    trait_id: DefId,
    t: Ty<'tcx>,
    depth: usize,
    receivers: &mut Vec<DefId>,
) -> Result<(), Stop<'tcx>> {
    if depth == 0 {
        return Err(Stop::Limit(t));
    }
    if t.has_param() || t.has_infer() || t.has_aliases() || t.has_escaping_bound_vars() {
        return Err(Stop::Unresolved(t));
    }
    if let Some(erased) = t
        .walk()
        .filter_map(|arg| arg.as_type())
        .find(|part| part.is_trait())
    {
        return Err(Stop::Erased(erased));
    }
    let method = tcx
        .associated_items(trait_id)
        .in_definition_order()
        .find(|item| item.name() == sym::fmt)
        .ok_or(Stop::Unresolved(t))?
        .def_id;
    let args = tcx.mk_args(&[t.into()]);
    let instance = ty::Instance::try_resolve(tcx, env, method, args)
        .ok()
        .flatten()
        .ok_or(Stop::Unresolved(t))?;
    let ty::InstanceKind::Item(selected) = instance.def else {
        return Err(Stop::Unresolved(t));
    };
    if let Some(adt) = t.ty_adt_def() {
        receivers.push(adt.did());
    }
    let mut descend = |field| prove(tcx, env, trait_id, field, depth - 1, receivers);
    let debug = tcx.is_diagnostic_item(sym::Debug, trait_id);
    if debug
        && tcx
            .trait_impl_of_assoc(selected)
            .is_some_and(|imp| derived_debug(tcx, imp))
    {
        let ty::Adt(adt, args) = *t.kind() else {
            return Err(Stop::Unresolved(t));
        };
        return adt.all_fields().try_for_each(|field| {
            let field = field.ty(tcx, args);
            descend(
                tcx.try_normalize_erasing_regions(env, field)
                    .map_err(|_| Stop::Unresolved(field.skip_norm_wip()))?,
            )
        });
    }
    if debug && literal_formatter(tcx, selected) {
        return Ok(());
    }
    match *t.kind() {
        ty::Ref(_, inner, _) if selected.krate == trait_id.krate => descend(inner),
        ty::Bool | ty::Char | ty::Int(_) | ty::Uint(_) | ty::Float(_) | ty::Str
            if selected.krate == trait_id.krate =>
        {
            Ok(())
        }
        ty::Slice(inner) | ty::Array(inner, _) if selected.krate == trait_id.krate => {
            descend(inner)
        }
        ty::Tuple(types) if selected.krate == trait_id.krate => types.iter().try_for_each(descend),
        ty::Adt(adt, args) if adt.did().krate == selected.krate => {
            pinned_adt(tcx, t, adt, args, debug, descend)
        }
        _ => Err(Stop::Unreviewed(t)),
    }
}

fn pinned_adt<'tcx>(
    tcx: TyCtxt<'tcx>,
    t: Ty<'tcx>,
    adt: ty::AdtDef<'tcx>,
    args: ty::GenericArgsRef<'tcx>,
    debug: bool,
    mut descend: impl FnMut(Ty<'tcx>) -> Result<(), Stop<'tcx>>,
) -> Result<(), Stop<'tcx>> {
    // These pinned standard impls write their own data or delegate only to their elements.
    let id = adt.did();
    let is = |name| tcx.is_diagnostic_item(name, id);
    let string = tcx
        .get_diagnostic_item(Symbol::intern("string_as_str"))
        .and_then(|method| tcx.impl_of_assoc(method))
        .map(|imp| tcx.type_of(imp).instantiate_identity().skip_norm_wip());
    if Some(t) == string || is(Symbol::intern("Path")) || is(Symbol::intern("PathBuf")) {
        Ok(())
    } else if debug && (is(sym::Option) || is(sym::Result)) {
        args.types().try_for_each(descend)
    } else if tcx.lang_items().owned_box() == Some(id)
        || is(sym::Vec)
        || is(sym::Rc)
        || is(sym::Arc)
    {
        descend(args.type_at(0))
    } else {
        Err(Stop::Unreviewed(t))
    }
}

fn record<'tcx>(
    st: &mut State,
    tcx: TyCtxt<'tcx>,
    (owner, module): (DefId, u32),
    (kind, trait_id): (Kind, DefId),
    input: Input<'tcx>,
    (span, location): (Span, Option<Location>),
) {
    let start = tcx
        .sess
        .source_map()
        .lookup_char_pos(span.source_callsite().lo());
    let path = items::relative(
        &st.root,
        &start.file.name.prefer_local_unconditionally().to_string(),
    );
    let written =
        matches!(start.file.name, FileName::Real(_)) && !std::path::Path::new(&path).is_absolute();
    let file = if written {
        st.names.text(&path)
    } else {
        items::file(tcx, st, owner)
    };
    let typing = ty::TypingEnv::post_analysis(tcx, tcx.typeck_root_def_id(owner));
    let mut receivers = Vec::new();
    let (ty, result) = match input {
        Input::Formatted(raw) if written => match tcx.try_normalize_erasing_regions(typing, raw) {
            Ok(ty) => (
                Some(ty),
                prove(tcx, typing, trait_id, ty, 32, &mut receivers),
            ),
            Err(_) => (None, Err(Stop::Unresolved(raw.skip_norm_wip()))),
        },
        Input::Formatted(raw) => (None, Err(Stop::Unresolved(raw.skip_norm_wip()))),
        Input::OutsideFormatting(ty) => (None, Err(Stop::OutsideFormatting(ty))),
    };
    let (stop, hop) = result.err().map_or((None, None), |stop| {
        let (why, hop) = stop.reason();
        (Some(st.names.text(why)), hop.map(|ty| st.names.text(&ty)))
    });
    st.formatting.push(Witness {
        kind,
        module,
        owner: st.names.def(tcx, owner),
        file,
        line: start.line,
        col: start.col.0,
        slot: location.map(|loc| {
            st.names
                .text(&format!("{:?}:{}", loc.block, loc.statement_index))
        }),
        trait_id: st.names.def(tcx, trait_id),
        ty: ty.map(|ty| st.names.text(&ty.to_string())),
        stop,
        hop,
        receivers: receivers
            .into_iter()
            .map(|id| st.names.def(tcx, id))
            .collect(),
    });
}

pub(crate) fn argument<'tcx>(
    st: &mut State,
    tcx: TyCtxt<'tcx>,
    at: (DefId, u32),
    ty: Ty<'tcx>,
    (span, loc): (Span, Location),
) {
    let ty::FnDef(def, args) = *ty.kind() else {
        return;
    };
    let Some(adt) = tcx
        .lang_items()
        .format_argument()
        .filter(|adt| adt.krate == def.krate)
    else {
        return;
    };
    let tr = match tcx.opt_item_name(def) {
        Some(sym::new_debug) => sym::Debug,
        Some(sym::new_display) => sym::Display,
        _ => return,
    };
    if let (Some(trait_id), Some(ty)) = (tcx.get_diagnostic_item(tr), args.types().next()) {
        if tcx
            .inherent_impl_of_assoc(def)
            .is_some_and(|imp| tcx.inherent_impls(adt).contains(&imp))
        {
            record(
                st,
                tcx,
                at,
                (Kind::Argument, trait_id),
                Input::Formatted(Unnormalized::new_wip(ty)),
                (span, Some(loc)),
            );
        }
    }
}

pub(crate) fn field<'tcx>(
    st: &mut State,
    tcx: TyCtxt<'tcx>,
    at: (DefId, u32),
    (from, to): (Ty<'tcx>, Ty<'tcx>),
    (span, loc): (Span, Location),
) {
    let (ty::Ref(_, src, _), ty::Ref(_, dst, _)) = (*from.kind(), *to.kind()) else {
        return;
    };
    let ty::Dynamic(traits, _) = *dst.kind() else {
        return;
    };
    let Some(debug) = tcx.get_diagnostic_item(sym::Debug) else {
        return;
    };
    if traits.principal_def_id() == Some(debug)
        && tcx
            .trait_impl_of_assoc(at.0)
            .is_some_and(|imp| derived_debug(tcx, imp))
    {
        record(
            st,
            tcx,
            at,
            (Kind::Field, debug),
            Input::Formatted(Unnormalized::new_wip(src)),
            (span, Some(loc)),
        );
    }
}

pub(crate) fn origin<'tcx>(
    st: &mut State,
    tcx: TyCtxt<'tcx>,
    at: (DefId, u32),
    (span, ty): (Span, Ty<'tcx>),
) {
    if let Some(debug) = tcx.get_diagnostic_item(sym::Debug) {
        let input = tcx
            .trait_impl_of_assoc(at.0)
            .filter(|imp| derived_debug(tcx, *imp))
            .map_or(Input::OutsideFormatting(ty), |imp| {
                Input::Formatted(tcx.type_of(imp).instantiate_identity())
            });
        record(st, tcx, at, (Kind::Origin, debug), input, (span, None));
    }
}
