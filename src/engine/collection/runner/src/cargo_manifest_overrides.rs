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
        entries(rel, text, replace, &mut found, Override::Replace);
    }
    Ok(found)
}

enum Override {
    Patch,
    Replace,
}

fn replacement(spec: &str) -> Option<&str> {
    let tail = spec.rsplit_once('#').map_or(spec, |(_, tail)| tail);
    let name = tail.split([':', '@']).next()?;
    (!name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
    .then_some(name)
}

fn entries(rel: &str, text: &str, table: &Item, found: &mut CargoOverrides, kind: Override) {
    let (what, invalid) = match kind {
        Override::Patch => ("A patch", "An invalid Cargo patch"),
        Override::Replace => ("A replace", "An invalid Cargo replace"),
    };
    let Some(entries) = table.as_table_like() else {
        found
            .all
            .get_or_insert_with(|| cite(rel, text, table.span(), invalid));
        return;
    };
    for (key, value) in entries.iter() {
        let span = entries
            .get_key_value(key)
            .and_then(|(key, _)| key.span())
            .or_else(|| value.span());
        let name = match kind {
            Override::Replace => replacement(key),
            Override::Patch => value
                .as_table_like()
                .and_then(|entry| match entry.get("package") {
                    None => Some(key),
                    Some(name) => name.as_str().filter(|s| !s.is_empty()),
                }),
        };
        if let Some(name) = name {
            found
                .packages
                .entry(name.to_owned())
                .or_insert_with(|| cite(rel, text, span, what));
        } else {
            let reason = if matches!(kind, Override::Patch) && value.as_table_like().is_some() {
                "An invalid Cargo patch rename"
            } else {
                invalid
            };
            found
                .all
                .get_or_insert_with(|| cite(rel, text, span, reason));
        }
    }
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
        entries(rel, text, registry, found, Override::Patch);
    }
}
