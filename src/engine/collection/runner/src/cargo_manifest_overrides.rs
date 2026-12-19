// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Parse Cargo patch and replace settings with source locations.

use archkeel_facts::cargo::{CargoCited, CargoOverrides, CargoProblem};
use toml_edit::{ImDocument, Item};

pub(super) fn document<'a>(rel: &str, text: &'a str) -> Result<ImDocument<&'a str>, CargoProblem> {
    ImDocument::parse(text).map_err(|error| {
        let line = error.span().map_or(1, |span| {
            text[..span.start].bytes().filter(|b| *b == b'\n').count() + 1
        });
        CargoProblem {
            file: rel.to_owned(),
            reason: format!("Cannot parse Cargo settings {rel} at line {line}: {error}"),
        }
    })
}

pub(super) fn cite(
    rel: &str,
    text: &str,
    span: Option<std::ops::Range<usize>>,
    what: &str,
) -> CargoCited {
    let line = span.map_or(0, |span| {
        text[..span.start].bytes().filter(|b| *b == b'\n').count() + 1
    });
    CargoCited {
        rel: rel.to_owned(),
        line: i64::try_from(line).unwrap_or(i64::MAX),
        excerpt: line
            .checked_sub(1)
            .and_then(|n| text.lines().nth(n))
            .unwrap_or("")
            .trim()
            .to_owned(),
        what: what.to_owned(),
    }
}

pub(super) fn parse(rel: &str, text: &str) -> Result<CargoOverrides, CargoProblem> {
    let doc = document(rel, text)?;
    let mut found = CargoOverrides::default();
    patches(rel, text, doc.get("patch"), &mut found);
    if let Some(replace) = doc.get("replace") {
        if let Some(entries) = replace.as_table_like() {
            for (spec, value) in entries.iter() {
                let span = entries
                    .get_key_value(spec)
                    .and_then(|(key, _)| key.span())
                    .or_else(|| value.span());
                let tail = spec.rsplit_once('#').map_or(spec, |(_, tail)| tail);
                let name = tail.split([':', '@']).next().unwrap_or("");
                if name.is_empty()
                    || name.starts_with(|c: char| c.is_ascii_digit())
                    || !name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                {
                    found
                        .all
                        .get_or_insert_with(|| cite(rel, text, span, "An invalid Cargo replace"));
                } else {
                    found
                        .packages
                        .entry(name.to_owned())
                        .or_insert_with(|| cite(rel, text, span, "A replace"));
                }
            }
        } else {
            found
                .all
                .get_or_insert_with(|| cite(rel, text, replace.span(), "An invalid Cargo replace"));
        }
    }
    Ok(found)
}

pub(super) fn patches(rel: &str, text: &str, patch: Option<&Item>, found: &mut CargoOverrides) {
    let Some(patch) = patch else { return };
    let Some(registries) = patch.as_table_like() else {
        found
            .all
            .get_or_insert_with(|| cite(rel, text, patch.span(), "An invalid Cargo patch"));
        return;
    };
    for (_, registry) in registries.iter() {
        let Some(entries) = registry.as_table_like() else {
            found
                .all
                .get_or_insert_with(|| cite(rel, text, registry.span(), "An invalid Cargo patch"));
            continue;
        };
        for (key, value) in entries.iter() {
            let span = entries
                .get_key_value(key)
                .and_then(|(key, _)| key.span())
                .or_else(|| value.span());
            let Some(entry) = value.as_table_like() else {
                found
                    .all
                    .get_or_insert_with(|| cite(rel, text, span, "An invalid Cargo patch"));
                continue;
            };
            let name = match entry.get("package") {
                None => key,
                Some(name) => match name.as_str() {
                    Some(name) if !name.is_empty() => name,
                    _ => {
                        found.all.get_or_insert_with(|| {
                            cite(rel, text, span, "An invalid Cargo patch rename")
                        });
                        continue;
                    }
                },
            };
            found
                .packages
                .entry(name.to_owned())
                .or_insert_with(|| cite(rel, text, span, "A patch"));
        }
    }
}
