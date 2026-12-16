// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Contract-owned scan scope: merge optional `archkeel.toml` technical settings with
//! `.archkeel.json` `scan` declarations and refuse conflicting scope overrides (OD-4).

use std::collections::BTreeSet;

use archkeel_facts::envelope::Profile;
use toml::{Table, Value};

use crate::config::{self, Config, Refused, Rejected};

/// Scan settings declared in a contract node or derived from deterministic project evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DeclaredScan {
    pub(crate) language: String,
    pub(crate) roots: Vec<String>,
    pub(crate) namespace: String,
    pub(crate) tsconfig: Option<String>,
}

impl DeclaredScan {
    pub(crate) fn from_tuple(
        scan: Option<(&str, &[String], &str, Option<&str>)>,
    ) -> Option<DeclaredScan> {
        scan.map(|(language, roots, namespace, tsconfig)| DeclaredScan {
            language: language.to_owned(),
            roots: roots.to_vec(),
            namespace: namespace.to_owned(),
            tsconfig: tsconfig.map(str::to_owned),
        })
    }
}

/// True when `payload` is a valid TOML file whose only table is an empty `[scan]` placeholder
/// (optionally containing only the shell's `root` locator) with no measurement settings.
pub(crate) fn is_empty_scan_stub(payload: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(payload) else {
        return false;
    };
    let Ok(raw) = text.parse::<Table>() else {
        return false;
    };
    if raw.len() != 1 {
        return false;
    }
    let Some(Value::Table(scan)) = raw.get("scan") else {
        return false;
    };
    scan.is_empty() || (scan.len() == 1 && scan.contains_key("root"))
}

/// Parse TOML configuration bytes, filling omitted `[scan]` scope fields from `defaults` when
/// `.archkeel.json` declares `scan` and `archkeel.toml` supplies technical settings.
///
/// Any scope field (`language`, `roots`, `namespace`, or `tsconfig`) in `archkeel.toml` that
/// contradicts `defaults` is refused explicitly so TOML can never silently reduce contract scope.
pub(crate) fn parse_with_defaults(
    payload: &[u8],
    name: &str,
    verification: bool,
    defaults: Option<&DeclaredScan>,
) -> Result<Config, Rejected> {
    let (scan, only_scan) = config::parse_raw_scan(payload, name)?;
    let Some(base) = defaults else {
        return config::from_table(&scan, only_scan, verification);
    };
    let contract = verification.then(|| config::CONTRACT_FILE.to_owned());
    check_raw_language(name, &scan, base).map_err(|reason| Rejected {
        reason,
        contract: contract.clone(),
    })?;
    let merged = merge_defaults(&scan, base);
    let effective = config::from_table(&merged, only_scan, verification)?;
    let expected = from_declared(base, verification)?;
    check_declared_scope(name, &effective, &expected, base)
        .map_err(|reason| Rejected { reason, contract })?;
    Ok(effective)
}

/// Build and validate a configuration directly from declared or inferred scan settings without
/// reading an `archkeel.toml` file.
pub(crate) fn from_declared(
    declared: &DeclaredScan,
    verification: bool,
) -> Result<Config, Rejected> {
    let table = merge_defaults(&Table::new(), declared);
    config::from_table(&table, true, verification)
}

fn merge_defaults(overrides: &Table, base: &DeclaredScan) -> Table {
    let mut table = overrides.clone();
    for (key, value) in [
        ("language", Value::String(base.language.clone())),
        (
            "roots",
            Value::Array(base.roots.iter().cloned().map(Value::String).collect()),
        ),
        ("namespace", Value::String(base.namespace.clone())),
    ] {
        table.entry(key).or_insert(value);
    }
    if let Some(tsconfig) = &base.tsconfig {
        table
            .entry("tsconfig")
            .or_insert_with(|| Value::String(tsconfig.clone()));
    }
    table
}

fn check_raw_language(name: &str, scan: &Table, base: &DeclaredScan) -> Result<(), Refused> {
    if let Some(Value::String(given)) = scan.get("language") {
        if given != &base.language {
            return Err(Refused::Invalid(format!(
                "{name} scan.language (\"{given}\") conflicts with .archkeel.json scan.language (\"{}\"): \
                 the contract owns measurement scope",
                base.language
            )));
        }
    }
    Ok(())
}

fn check_declared_scope(
    name: &str,
    effective: &Config,
    expected: &Config,
    base: &DeclaredScan,
) -> Result<(), Refused> {
    if effective.profile != expected.profile {
        return Err(Refused::Invalid(format!(
            "{name} scan.language conflicts with .archkeel.json scan.language (\"{}\"): \
             the contract owns measurement scope",
            base.language
        )));
    }
    let actual_roots: BTreeSet<&str> = effective.roots.iter().map(String::as_str).collect();
    let expected_roots: BTreeSet<&str> = expected.roots.iter().map(String::as_str).collect();
    if actual_roots != expected_roots {
        return Err(Refused::Invalid(format!(
            "{name} scan.roots ({:?}) conflicts with .archkeel.json scan.roots ({:?}): \
             the contract owns measurement scope",
            effective.roots, expected.roots
        )));
    }
    if effective.namespace != expected.namespace {
        return Err(Refused::Invalid(format!(
            "{name} scan.namespace (\"{}\") conflicts with .archkeel.json scan.namespace (\"{}\"): \
             the contract owns measurement scope",
            effective.namespace, expected.namespace
        )));
    }
    if expected.profile == Profile::TypeScript
        && config::posix(&effective.tsconfig) != config::posix(&expected.tsconfig)
    {
        return Err(Refused::Invalid(format!(
            "{name} scan.tsconfig (\"{}\") conflicts with .archkeel.json scan.tsconfig (\"{}\"): \
             the contract owns measurement scope",
            effective.tsconfig, expected.tsconfig
        )));
    }
    Ok(())
}
