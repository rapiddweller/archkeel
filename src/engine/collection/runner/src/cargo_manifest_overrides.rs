// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read only Cargo manifest patch and replace declarations (AD-774).

use archkeel_facts::cargo::{CargoOverrides, CargoProblem};
use toml::{Table, Value};

use super::{cited, find_line};

pub(super) fn parse(rel: &str, text: &str) -> Result<CargoOverrides, CargoProblem> {
    let table = toml::from_str::<Table>(text).map_err(|error| {
        let offset = error.span().map_or(0, |span| span.start).min(text.len());
        let line = text[..offset].bytes().filter(|byte| *byte == b'\n').count() + 1;
        CargoProblem {
            file: rel.to_owned(),
            reason: format!("Cannot parse Cargo manifest {rel} at line {line}: {error}"),
        }
    })?;
    let mut found = CargoOverrides::default();
    patches(rel, text, &table, &mut found);
    if let Some(replace) = table.get("replace") {
        let Some(entries) = replace.as_table() else {
            found.all = Some(cited(rel, 1, "", "An invalid Cargo replace"));
            return Ok(found);
        };
        for spec in entries.keys() {
            let tail = spec
                .rsplit_once('#')
                .map_or(spec.as_str(), |(_, tail)| tail);
            let name = tail.split([':', '@']).next().unwrap_or("");
            if name.is_empty()
                || name.starts_with(|c: char| c.is_ascii_digit())
                || !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                found.all = Some(cited(rel, 1, "", "An invalid Cargo replace"));
            } else {
                found
                    .packages
                    .entry(name.to_owned())
                    .or_insert_with(|| find_line(rel, text, "replace", spec, "A replace"));
            }
        }
    }
    Ok(found)
}

pub(super) fn patches(rel: &str, text: &str, table: &Table, found: &mut CargoOverrides) {
    if let Some(patch) = table.get("patch") {
        let Some(registries) = patch.as_table() else {
            found
                .all
                .get_or_insert_with(|| cited(rel, 1, "", "An invalid Cargo patch"));
            return;
        };
        for (registry, entries) in registries {
            let Some(entries) = entries.as_table() else {
                found
                    .all
                    .get_or_insert_with(|| cited(rel, 1, "", "An invalid Cargo patch"));
                continue;
            };
            for (key, value) in entries {
                let Some(entry) = value.as_table() else {
                    found
                        .all
                        .get_or_insert_with(|| cited(rel, 1, "", "An invalid Cargo patch"));
                    continue;
                };
                let name = match entry.get("package") {
                    None => key.as_str(),
                    Some(Value::String(name)) => name,
                    Some(_) => {
                        found.all.get_or_insert_with(|| {
                            cited(rel, 1, "", "An invalid Cargo patch rename")
                        });
                        continue;
                    }
                };
                found.packages.entry(name.to_owned()).or_insert_with(|| {
                    find_line(rel, text, &format!("patch.{registry}"), key, "A patch")
                });
            }
        }
    }
}
