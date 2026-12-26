// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Record kind and field inventory comparison against a declared record or projection.

use std::collections::{HashMap, HashSet};

use archkeel_contract::{DeclaredTypeSpec, EntityKind, VisibilityKind};
use archkeel_model::{SymbolEntity, Symbols};

use crate::signature_annotation::{annotation_of, short_name, text, Dialect, Found, Written};

pub(super) fn record_kind_holds(entity: &SymbolEntity, found: &mut Found) -> bool {
    if entity.kind == EntityKind::Enum {
        found.differ("kind", "record".to_owned(), "enumeration");
        return false;
    }
    if !matches!(
        entity.kind,
        EntityKind::Class | EntityKind::Interface | EntityKind::Mixin
    ) {
        found
            .unmeasured
            .push("record field inventory not measured for this symbol kind".to_owned());
        return false;
    }
    true
}

pub(super) fn check_record(
    language: Dialect<'_>,
    spec: &DeclaredTypeSpec,
    entity: &SymbolEntity,
    symbols: &Symbols,
    found: &mut Found,
) {
    if !record_kind_holds(entity, found) {
        return;
    }
    let inventory = symbols.check_member_inventory(&entity.id, &[EntityKind::Attribute]);
    let complete = inventory.is_ok();
    found.unmeasured.extend(inventory.err());
    let attrs = direct_children(symbols, &entity.id, EntityKind::Attribute);
    if attrs
        .iter()
        .any(|field| field.member_binding_static == Some(false))
    {
        found
            .unmeasured
            .push("the field owner can change".to_owned());
        return;
    }
    let by_name: HashMap<&str, &SymbolEntity> = attrs
        .iter()
        .map(|attr| (short_name(&attr.name), *attr))
        .collect();
    let mut declared_names = HashSet::new();
    for field in &spec.fields {
        declared_names.insert(field.name.as_str());
        let place = format!("field {}", field.name);
        let Some(observed) = by_name.get(field.name.as_str()).copied() else {
            if complete {
                found.differ(&place, text(&field.ty), "missing");
            }
            continue;
        };
        match observed.visibility.kind {
            VisibilityKind::Public => match observed.annotation.as_deref() {
                None if observed.annotation_shape.is_some() => found
                    .unmeasured
                    .push(format!("annotation not resolved: {place}")),
                None => found
                    .unmeasured
                    .push(format!("annotation missing: {place}")),
                Some(ann) => {
                    let written = Written {
                        text: ann,
                        shape: observed.annotation_shape.as_ref(),
                    };
                    annotation_of(language, &place, &field.ty, written, found);
                }
            },
            VisibilityKind::Unknown => found
                .unmeasured
                .push(format!("field visibility not measured: {}", field.name)),
            vis => found.differ(&place, "public".to_owned(), visibility_label(vis)),
        }
    }
    for attr in attrs {
        let name = short_name(&attr.name);
        if declared_names.contains(name) {
            continue;
        }
        match attr.visibility.kind {
            VisibilityKind::Public => found.differ(
                &format!("field {name}"),
                "absent".to_owned(),
                attr.annotation.as_deref().unwrap_or("public"),
            ),
            VisibilityKind::Unknown => found
                .unmeasured
                .push(format!("field visibility not measured: {name}")),
            VisibilityKind::Private | VisibilityKind::Package | VisibilityKind::Protected => {}
        }
    }
}

pub(super) fn direct_children<'a>(
    symbols: &'a Symbols,
    owner_id: &str,
    kind: EntityKind,
) -> Vec<&'a SymbolEntity> {
    symbols
        .entities()
        .iter()
        .filter(|e| e.parent.as_deref() == Some(owner_id) && e.kind == kind)
        .collect()
}

fn visibility_label(kind: VisibilityKind) -> &'static str {
    match kind {
        VisibilityKind::Public => "public",
        VisibilityKind::Package => "package",
        VisibilityKind::Private => "private",
        VisibilityKind::Protected => "protected",
        VisibilityKind::Unknown => "unknown",
    }
}
