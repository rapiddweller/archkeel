// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Compare the complete inventory of an enumeration and each measured payload.

use std::collections::{HashMap, HashSet};

use archkeel_contract::{DeclaredVariant, EntityKind};
use archkeel_facts::type_shape::{Family, TypeShape};
use archkeel_model::{SymbolEntity, Symbols};

use crate::signature_annotation::{annotation_of, short_name, text, Found};
use crate::type_names::Names;

pub(super) fn check_enum_variants(
    names: &Names<'_>,
    variants: &[DeclaredVariant],
    entity: &SymbolEntity,
    symbols: &Symbols,
) -> Found {
    let mut out = Found::default();
    if entity.kind != EntityKind::Enum {
        if matches!(
            entity.kind,
            EntityKind::Class | EntityKind::Interface | EntityKind::Mixin
        ) {
            out.differ("kind", "enumeration".to_owned(), "record");
        } else {
            out.unmeasured
                .push("enumeration members not measured for this symbol kind".to_owned());
        }
        return out;
    }
    if let Err(why) = symbols.check_member_inventory(&entity.id, &[EntityKind::Attribute]) {
        out.unmeasured.push(why);
        return out;
    }
    let observed =
        super::record_conformity::direct_children(symbols, &entity.id, EntityKind::EnumLiteral);
    let by_name: HashMap<_, _> = observed
        .iter()
        .map(|variant| (short_name(&variant.name), *variant))
        .collect();
    let mut declared_names = HashSet::new();
    for variant in variants {
        declared_names.insert(variant.name.as_str());
        let Some(obs) = by_name.get(variant.name.as_str()) else {
            out.differ(
                &format!("variant {}", variant.name),
                variant_summary(variant),
                "missing",
            );
            continue;
        };
        compare_variant_fields(names, variant, obs, &mut out);
    }
    for variant in observed {
        let name = short_name(&variant.name);
        if !declared_names.contains(name) {
            out.differ(
                &format!("variant {name}"),
                "absent".to_owned(),
                variant
                    .annotation_shape
                    .as_ref()
                    .map_or("present", TypeShape::text),
            );
        }
    }
    out
}

fn compare_variant_fields(
    names: &Names<'_>,
    variant: &DeclaredVariant,
    observed: &SymbolEntity,
    out: &mut Found,
) {
    let place = format!("variant {}", variant.name);
    let missing = || format!("variant fields not measured: {}", variant.name);
    let (named, fields, display): (bool, &[_], &str) = match &observed.annotation_shape {
        Some(TypeShape::Nothing {}) => (false, &[], "unit"),
        Some(TypeShape::Collection {
            family: Family::Tuple,
            name,
            args,
            text,
            open_end: false,
        }) if matches!(name.as_str(), "tuple" | "record") => (name == "record", args, text),
        _ => {
            out.unmeasured.push(missing());
            return;
        }
    };
    if fields.len() != variant.fields.len() {
        out.differ(&place, variant_summary(variant), display);
        return;
    }
    let mut labels = HashMap::new();
    if named {
        for field in fields {
            let TypeShape::Annotated { text, inner } = field else {
                out.unmeasured.push(missing());
                return;
            };
            if labels.insert(text, inner.as_ref()).is_some() {
                out.unmeasured.push(missing());
                return;
            }
        }
    }
    for (field, position) in variant.fields.iter().zip(fields) {
        let fplace = format!("{place}.{}", field.name);
        let shape = if named {
            labels.get(&field.name).copied()
        } else {
            Some(position)
        };
        match shape {
            Some(ty) => annotation_of(names, &fplace, &field.ty, Some(ty), out),
            None => out.differ(&fplace, text(&field.ty), "missing"),
        }
    }
}

fn variant_summary(variant: &DeclaredVariant) -> String {
    if variant.fields.is_empty() {
        return "unit".to_owned();
    }
    let fields: Vec<String> = variant
        .fields
        .iter()
        .map(|f| format!("{}: {}", f.name, text(&f.ty)))
        .collect();
    format!("{{ {} }}", fields.join(", "))
}
