// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Proof of a projection on a resolved symbol site (AD-4114).

use crate::requires::requires_aliases::ReexportAliases;
use archkeel_contract::{Component, DeclaredTypeKind, EntityKind, MemberUse, VisibilityKind};
use archkeel_model::{owner_of, Model, SymbolEntity, Symbols};

/// True when `owner` is a projection or selected-fields record of `target`.
/// Returns `None` when an active selected-fields record lacks a binding.
pub(super) fn owner(
    model: &Model,
    target: &Component,
    owner: &SymbolEntity,
    aliases: &ReexportAliases,
) -> Option<bool> {
    let label = target.label().as_text();
    let mut unbound = false;
    let bindings = model.declared_types().iter().filter_map(|ty| {
        let active = ty.component == label && ty.lifecycle.is_none();
        let selected = ty.kind == DeclaredTypeKind::SelectedRecord;
        if !active || (!selected && ty.kind != DeclaredTypeKind::Projection) {
            return None;
        }
        unbound |= selected && ty.binding.is_none();
        ty.binding.as_ref().map(|b| b.replacen(':', ".", 1))
    });
    match aliases.any_equivalent(bindings, &owner.name) {
        Some(true) => Some(true),
        _ if unbound => None,
        other => other,
    }
}

pub(super) fn public_field(
    model: &Model,
    symbols: &Symbols,
    aliases: &ReexportAliases,
    target: &Component,
    used: &MemberUse,
    owner: &SymbolEntity,
    member: &SymbolEntity,
) -> Option<bool> {
    match member.visibility.kind {
        VisibilityKind::Private | VisibilityKind::Protected | VisibilityKind::Package => {
            return Some(false)
        }
        VisibilityKind::Unknown => return None,
        VisibilityKind::Public => {}
    }
    let (module, name) = used.type_binding.as_deref()?.split_once(':')?;
    if owner.conditional
        || member.conditional
        || !matches!(
            owner.kind,
            EntityKind::Class | EntityKind::Interface | EntityKind::Mixin
        )
        || member.member_binding_static == Some(false)
        || owner.member_binding_static == Some(false)
        || aliases.is_ambiguous(&owner.name)
        || symbols.definitions(&owner.name).count() != 1
        || symbols.definitions(&member.name).count() != 1
    {
        return None;
    }
    if model.component_by_id(owner_of(model, module)?)? != target {
        return Some(false);
    }
    crate::crossing::covers_port(model, target, module, name).ok()
}
