// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Enumeration variant comparison against declared `DeclaredVariant` specs.

use std::collections::{HashMap, HashSet};

use archkeel_contract::{DeclaredVariant, EntityKind};
use archkeel_model::{SymbolEntity, Symbols};

use crate::signature_annotation::{
    annotation_of, short_name, text, Dialect, Found, Language, Written,
};

pub(super) fn check_enum_variants(
    language: Dialect<'_>,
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
    let observed: Vec<&SymbolEntity> = symbols
        .entities()
        .iter()
        .filter(|e| {
            e.parent.as_deref() == Some(entity.id.as_str()) && e.kind == EntityKind::EnumLiteral
        })
        .collect();
    let by_name: HashMap<&str, &SymbolEntity> = observed
        .iter()
        .map(|variant| (short_name(&variant.name), *variant))
        .collect();
    let mut declared_names = HashSet::new();
    for variant in variants {
        declared_names.insert(variant.name.as_str());
        let Some(obs) = by_name.get(variant.name.as_str()).copied() else {
            out.differ(
                &format!("variant {}", variant.name),
                variant_summary(variant),
                "missing",
            );
            continue;
        };
        compare_variant_fields(language, variant, obs, &mut out);
    }
    for variant in observed {
        let name = short_name(&variant.name);
        if !declared_names.contains(name) {
            out.differ(
                &format!("variant {name}"),
                "absent".to_owned(),
                variant.annotation.as_deref().unwrap_or("unit"),
            );
        }
    }
    out
}

fn compare_variant_fields(
    language: Dialect<'_>,
    variant: &DeclaredVariant,
    observed: &SymbolEntity,
    out: &mut Found,
) {
    let place = format!("variant {}", variant.name);
    let Some(raw) = observed.annotation.as_deref().map(str::trim) else {
        if !variant.fields.is_empty() {
            if language.language == Language::Rust {
                out.differ(&place, variant_summary(variant), "unit");
            } else {
                out.unmeasured
                    .push(format!("variant fields not measured: {}", variant.name));
            }
        }
        return;
    };
    let named = raw.strip_prefix('{').and_then(|s| s.strip_suffix('}'));
    let positional = raw.strip_prefix('(').and_then(|s| s.strip_suffix(')'));
    if variant.fields.is_empty() {
        // A plain declaration constrains field count, not the Rust constructor syntax.
        if language.language == Language::Rust
            && named.or(positional).is_some_and(|s| s.trim().is_empty())
        {
            return;
        }
        if raw.starts_with('{') || raw.starts_with('(') {
            out.differ(&place, "unit".to_owned(), raw);
        }
        return;
    }
    if let Some(inner) = named {
        let parsed = parse_named_fields(inner);
        let obs_map: HashMap<&str, &str> = parsed.iter().copied().collect();
        let mut declared = HashSet::new();
        for field in &variant.fields {
            declared.insert(field.name.as_str());
            let fplace = format!("{place}.{}", field.name);
            match obs_map.get(field.name.as_str()).copied() {
                None => out.differ(&fplace, text(&field.ty), "missing"),
                Some(ty) => annotation_of(language, &fplace, &field.ty, Written::text(ty), out),
            }
        }
        for (name, ty) in parsed {
            if !declared.contains(name) {
                out.differ(&format!("{place}.{name}"), "absent".to_owned(), ty);
            }
        }
    } else if let Some(inner) = positional {
        let obs_types = split_top_level(inner);
        if obs_types.len() != variant.fields.len() {
            out.differ(&format!("{place} fields"), variant_summary(variant), raw);
            return;
        }
        for (field, obs_ty) in variant.fields.iter().zip(obs_types) {
            let fplace = format!("{place}.{}", field.name);
            annotation_of(language, &fplace, &field.ty, Written::text(obs_ty), out);
        }
    } else {
        out.unmeasured
            .push(format!("variant payload form not mapped: {raw}"));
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

fn parse_named_fields(text: &str) -> Vec<(&str, &str)> {
    split_top_level(text)
        .into_iter()
        .filter_map(|part| part.split_once(':').map(|(k, v)| (k.trim(), v.trim())))
        .collect()
}

fn split_top_level(text: &str) -> Vec<&str> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let (mut paren, mut bracket, mut brace, mut angle) = (0usize, 0usize, 0usize, 0usize);
    let mut parts = Vec::new();
    let mut start = 0usize;
    let bytes = trimmed.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        match b {
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'[' => bracket += 1,
            b']' => bracket = bracket.saturating_sub(1),
            b'{' => brace += 1,
            b'}' => brace = brace.saturating_sub(1),
            b'<' => angle += 1,
            b'>' if idx > 0 && bytes[idx - 1] != b'-' && bytes[idx - 1] != b'=' => {
                angle = angle.saturating_sub(1);
            }
            b',' if paren == 0 && bracket == 0 && brace == 0 && angle == 0 => {
                let piece = trimmed[start..idx].trim();
                if !piece.is_empty() {
                    parts.push(piece);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = trimmed[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}
