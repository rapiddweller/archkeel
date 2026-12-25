// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written call sites of a module and the offsets that `ty` navigation asks for (AD-4408).

use ruff_python_ast::helpers::any_over_body;
use ruff_python_ast::{Expr, ExprCall};
use ruff_text_size::Ranged;

use crate::module::Module;

pub(super) enum ReceiverKind {
    Super,
    Name,
    Call,
    Expr,
}

pub(super) struct ReceiverSite {
    pub(super) method: String,
    pub(super) offset: u32,
    pub(super) kind: ReceiverKind,
}

pub(super) type CallSite = ((usize, usize), u32, Option<ReceiverSite>);

pub(super) fn call_sites(module: &Module) -> Vec<CallSite> {
    let mut sites = Vec::new();
    any_over_body(&module.tree.body, |expr| {
        if let Expr::Call(call) = expr {
            sites.extend(to_call_site(call));
        }
        false
    });
    sites
}

fn to_call_site(call: &ExprCall) -> Option<CallSite> {
    let callee = callee_offset(call)?;
    let receiver = match &*call.func {
        Expr::Attribute(a) => receiver_offset(&a.value).map(|(offset, kind)| ReceiverSite {
            method: a.attr.to_string(),
            offset,
            kind,
        }),
        _ => None,
    };
    Some((
        (call.start().to_usize(), call.end().to_usize()),
        callee,
        receiver,
    ))
}

fn callee_offset(call: &ExprCall) -> Option<u32> {
    let pos = match &*call.func {
        Expr::Name(name) => name.start(),
        Expr::Attribute(attr) => attr.attr.start(),
        _ => return None,
    };
    u32::try_from(pos.to_usize()).ok()
}

fn receiver_offset(expr: &Expr) -> Option<(u32, ReceiverKind)> {
    let (pos, kind) = match expr {
        Expr::Name(name) => (name.start(), ReceiverKind::Name),
        Expr::Attribute(attr) => (attr.attr.start(), ReceiverKind::Expr),
        Expr::Call(call) => match &*call.func {
            Expr::Name(n) if n.id.as_str() == "super" && call.arguments.is_empty() => {
                (n.start(), ReceiverKind::Super)
            }
            _ => (call.arguments.start(), ReceiverKind::Call),
        },
        Expr::Subscript(sub) => (sub.value.end(), ReceiverKind::Expr),
        _ => return None,
    };
    u32::try_from(pos.to_usize()).ok().map(|p| (p, kind))
}
