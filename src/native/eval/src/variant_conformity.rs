// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Enumeration variant comparison against declared `DeclaredVariant` specs.

use std::collections::{HashMap, HashSet};

use archkeel_contract::{DeclaredType, DeclaredVariant, EntityKind};
use archkeel_model::{SymbolEntity, Symbols};

use crate::signature_annotation::{compare_for, text, Compared, Language};

pub(super) struct VariantOutcome {
    pub(super) differences: Vec<(String, String, String)>,
    pub(super) unmeasured: Vec<String>,
}

impl VariantOutcome {
    fn differ(&mut self, place: &str, declared: String, observed: &str) {
        self.differences
            .push((place.to_owned(), declared, observed.to_owned()));
    }

    fn compare_type(
        &mut self,
        language: Language,
        place: &str,
        declared: &DeclaredType,
        obs: &str,
    ) {
        match compare_for(language, declared, obs) {
            Compared::Same => {}
            Compared::Differ => self.differ(place, text(declared), obs),
            Compared::Unmapped => self
                .unmeasured
                .push(format!("annotation form not mapped: {obs}")),
        }
    }
}

pub(super) fn check_enum_variants(
    language: Language,
    variants: &[DeclaredVariant],
    entity: &SymbolEntity,
    symbols: &Symbols,
) -> VariantOutcome {
    let mut out = VariantOutcome {
        differences: Vec::new(),
        unmeasured: Vec::new(),
    };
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
    language: Language,
    variant: &DeclaredVariant,
    observed: &SymbolEntity,
    out: &mut VariantOutcome,
) {
    let place = format!("variant {}", variant.name);
    let Some(raw) = observed.annotation.as_deref().map(str::trim) else {
        if !variant.fields.is_empty() {
            if language == Language::Rust {
                out.differ(&place, variant_summary(variant), "unit");
            } else {
                out.unmeasured
                    .push(format!("variant fields not measured: {}", variant.name));
            }
        }
        return;
    };
    if variant.fields.is_empty() {
        if raw.starts_with('{') || raw.starts_with('(') {
            out.differ(&place, "unit".to_owned(), raw);
        }
        return;
    }
    if let Some(inner) = raw.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        let parsed = parse_named_fields(inner);
        let obs_map: HashMap<&str, &str> = parsed.iter().copied().collect();
        let mut declared = HashSet::new();
        for field in &variant.fields {
            declared.insert(field.name.as_str());
            let fplace = format!("{place}.{}", field.name);
            match obs_map.get(field.name.as_str()).copied() {
                None => out.differ(&fplace, text(&field.ty), "missing"),
                Some(ty) => out.compare_type(language, &fplace, &field.ty, ty),
            }
        }
        for (name, ty) in parsed {
            if !declared.contains(name) {
                out.differ(&format!("{place}.{name}"), "absent".to_owned(), ty);
            }
        }
    } else if let Some(inner) = raw.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        let obs_types = split_top_level(inner);
        if obs_types.len() != variant.fields.len() {
            out.differ(&format!("{place} fields"), variant_summary(variant), raw);
            return;
        }
        for (field, obs_ty) in variant.fields.iter().zip(obs_types) {
            let fplace = format!("{place}.{}", field.name);
            out.compare_type(language, &fplace, &field.ty, obs_ty);
        }
    } else {
        out.unmeasured
            .push(format!("variant payload form not mapped: {raw}"));
    }
}

fn short_name(qualified: &str) -> &str {
    qualified.rsplit('.').next().unwrap_or(qualified)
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
