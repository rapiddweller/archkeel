// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decide if the grants of a reader permit one member of another component.

use std::collections::HashMap;

use archkeel_contract::{
    Component, DeclaredTypeKind, EntityKind, MemberUse, Requirement, Selector,
};
use archkeel_model::{Model, SymbolEntity, Symbols};

use super::audit::short_name_of;
use crate::requires::requires_aliases::ReexportAliases;
use crate::requires_cause::RequiresCause;

#[path = "requires_projection.rs"]
mod projection;

pub(super) fn requirement_on<'c>(
    source: &'c Component,
    target: &Component,
) -> Option<&'c Requirement> {
    let mut requires = source.requires().iter().flatten();
    requires.find(|requirement| requirement.component() == target.label())
}

pub(super) enum Permission {
    Allowed,
    Ambiguous,
    Denied(String, RequiresCause),
}

pub(super) fn check_member_permission(
    requirement: Option<&Requirement>,
    member: &SymbolEntity,
    owner_entity: &SymbolEntity,
    target: &Component,
    opaque_types: &HashMap<&str, Vec<String>>,
    aliases: &ReexportAliases,
    evidence: (&Model, &Symbols),
) -> Permission {
    // Without a `requires` entry the whole dependency is undeclared, not one port.
    let unlisted = if requirement.is_some() {
        RequiresCause::MissingPort
    } else {
        RequiresCause::Undeclared
    };
    let member_short = short_name_of(&member.name);
    let owner_short = short_name_of(&owner_entity.name);
    match method_matches(
        target.planned().iter().flatten(),
        member,
        member_short,
        owner_entity,
        aliases,
    ) {
        Some(true) => {
            return Permission::Denied(format!("planned:{owner_short}.{member_short}"), unlisted)
        }
        None => return Permission::Ambiguous,
        Some(false) => {}
    }
    if let Some(permission) = requirement.and_then(|grant| {
        declared_member_permission(grant, member, owner_entity, aliases, target, evidence)
    }) {
        return permission;
    }
    // An unrelated operation or module grant does not select a record projection.
    match projection::owner(evidence.0, target, owner_entity, aliases) {
        Some(true) => {
            return Permission::Denied(format!("uses:{owner_short}.{member_short}"), unlisted)
        }
        None => return Permission::Ambiguous,
        Some(false) => {}
    }
    if member.kind == EntityKind::Attribute {
        return match is_opaque(target, owner_entity, opaque_types, aliases) {
            Some(true) => {
                Permission::Denied(format!("opaque:{owner_short}.{member_short}"), unlisted)
            }
            None => Permission::Ambiguous,
            Some(false) => Permission::Allowed,
        };
    }
    Permission::Allowed
}

/// True when `requirement` must name each field of the type, also a field that nobody recorded.
pub(super) fn needs_field_grant(
    requirement: Option<&Requirement>,
    owner: &SymbolEntity,
    target: &Component,
    opaque_types: &HashMap<&str, Vec<String>>,
    aliases: &ReexportAliases,
    model: &Model,
) -> bool {
    requirement.is_some_and(|grant| lists_members(grant, owner, aliases) != Some(false))
        || projection::owner(model, target, owner, aliases) != Some(false)
        || is_opaque(target, owner, opaque_types, aliases) != Some(false)
}

fn is_opaque(
    target: &Component,
    owner: &SymbolEntity,
    opaque_types: &HashMap<&str, Vec<String>>,
    aliases: &ReexportAliases,
) -> Option<bool> {
    let bindings = opaque_types.get(target.label().as_text());
    aliases.any_equivalent(bindings.into_iter().flatten(), &owner.name)
}

/// True when the grant permits only the members of the type that it names.
fn lists_members(
    grant: &Requirement,
    owner: &SymbolEntity,
    aliases: &ReexportAliases,
) -> Option<bool> {
    if !grant.uses().is_empty() {
        return Some(true);
    }
    let bindings = grant.type_bindings().iter();
    let names = bindings.map(|binding| binding.replacen(':', ".", 1));
    aliases.any_equivalent(names, &owner.name)
}

fn declared_member_permission(
    grant: &Requirement,
    member: &SymbolEntity,
    owner: &SymbolEntity,
    aliases: &ReexportAliases,
    target: &Component,
    (model, symbols): (&Model, &Symbols),
) -> Option<Permission> {
    let restricted = lists_members(grant, owner, aliases);
    let member_name = short_name_of(&member.name);
    let mut ambiguous = restricted.is_none();
    for used in grant.uses() {
        let projected = member.kind == EntityKind::Attribute && used.projection;
        if !projected && !used.members.iter().any(|m| m == member_name) {
            continue;
        }
        let permitted = match member_use_matches(used, owner, aliases) {
            Some(true) if projected => {
                projection::public_field(model, symbols, aliases, target, used, owner, member)
            }
            // A named grant on a projected record can only be a method. On a selected-fields
            // record, the member kind must match its declaration; a collision stays ambiguous.
            Some(true) => {
                let target_ty = model.declared_types().iter().find(|ty| {
                    ty.component == target.label().as_text() && ty.name == used.type_name
                });
                match target_ty {
                    Some(ty) if ty.kind == DeclaredTypeKind::Projection => {
                        Some(member.kind == EntityKind::Method)
                    }
                    Some(ty) if ty.kind == DeclaredTypeKind::SelectedRecord => {
                        let is_field = ty.fields.iter().any(|f| f.name == member_name);
                        let is_method = ty.methods.iter().any(|m| m == member_name);
                        match (is_field, is_method) {
                            (true, true) => None,
                            (true, false) => Some(member.kind == EntityKind::Attribute),
                            (false, true) => Some(member.kind == EntityKind::Method),
                            (false, false) => Some(false),
                        }
                    }
                    _ => Some(true),
                }
            }
            other => other,
        };
        match permitted {
            Some(true) => return Some(Permission::Allowed),
            None => ambiguous = true,
            Some(false) => {}
        }
    }
    if member.kind == EntityKind::Method {
        match method_matches(
            grant.operation_and_module_ports(),
            member,
            member_name,
            owner,
            aliases,
        ) {
            Some(true) => return Some(Permission::Allowed),
            None => ambiguous = true,
            Some(false) => {}
        }
    }
    if restricted == Some(false) {
        return None;
    }
    if ambiguous {
        return Some(Permission::Ambiguous);
    }
    let type_name = short_name_of(&owner.name);
    Some(Permission::Denied(
        format!("uses:{type_name}.{member_name}"),
        RequiresCause::DeniedMember {
            type_name: type_name.to_owned(),
            member: member_name.to_owned(),
        },
    ))
}

fn member_use_matches(
    used: &MemberUse,
    owner_entity: &SymbolEntity,
    aliases: &ReexportAliases,
) -> Option<bool> {
    if let Some(binding) = used.type_binding.as_deref() {
        let bound = binding.replacen(':', ".", 1);
        return aliases.equivalent(&bound, &owner_entity.name);
    }
    (!aliases.is_ambiguous(&owner_entity.name))
        .then(|| short_name_of(&owner_entity.name) == used.type_name)
}

fn method_matches<'a>(
    through: impl Iterator<Item = &'a Selector>,
    member: &SymbolEntity,
    member_short: &str,
    owner_entity: &SymbolEntity,
    aliases: &ReexportAliases,
) -> Option<bool> {
    let mut owners = Vec::new();
    for p in through {
        let port = p.as_text().replacen(':', ".", 1);
        if port == member.name {
            return Some(true);
        }
        if let Some((owner, _)) = port.rsplit_once('.').filter(|(_, m)| *m == member_short) {
            owners.push(owner.to_owned());
        }
    }
    aliases.any_equivalent(owners, &owner_entity.name)
}
