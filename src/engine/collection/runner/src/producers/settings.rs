// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Combine declared scope and language-specific settings into one validated scan.

use super::project_files::ProjectTree;
use super::{python, typescript};
use crate::config::{
    collector_limits, invalid, parse_raw_scan, roots, stated_root, Config, Refused, Rejected,
    CONTRACT_FILE,
};
use crate::config_scope::DeclaredScan;
use crate::git::GitListing;
use crate::refusal::{refused, Refusal};
use crate::repository::Root;
use archkeel_facts::envelope::Profile;
use serde::Serialize;
use std::collections::BTreeSet;
use toml::{Table, Value};

/// Normalized collection-affecting settings for one scan part (zero rule content).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PartPolicy {
    pub(super) profile: Profile,
    roots: Vec<String>,
    namespace: String,
    tsconfig: String,
    bundler: bool,
    assembly_manifest: Option<String>,
    assembly_page: Option<String>,
    exclude_test_sources: bool,
    python: Option<String>,
    import_roots_ambiguous: bool,
    typescript_declarations: bool,
}

impl PartPolicy {
    pub(crate) fn from_config(config: &Config) -> Self {
        PartPolicy {
            profile: config.profile,
            roots: config.roots.clone(),
            namespace: config.namespace.clone(),
            tsconfig: config.tsconfig.clone(),
            bundler: config.bundler,
            assembly_manifest: config.assembly_manifest.clone(),
            assembly_page: config.assembly_page.clone(),
            exclude_test_sources: config.exclude_test_sources,
            python: config.python.clone(),
            import_roots_ambiguous: config.import_roots_ambiguous,
            typescript_declarations: config.typescript_declarations,
        }
    }
}

/// The fields that `[scan]` must have and may have (`_REQUIRED_SCAN`, `_OPTIONAL_SCAN`).
const REQUIRED: [&str; 2] = ["roots", "namespace"];
const OPTIONAL: [&str; 13] = [
    "language",
    "tsconfig",
    "collector_argv",
    "collector_output_limit_bytes",
    "collector_timeout_seconds",
    "bundler",
    "assembly_manifest",
    "assembly_page",
    "exclude_test_sources",
    "python",
    "import_roots_ambiguous",
    // AD-3420: the TypeScript scan asks for the declarations of the project compiler.
    "typescript_declarations",
    // AD-776: the folder of the scan root, from the folder of this file. The shell reads it.
    "root",
];
/// The keys that an earlier release read. Each is refused by name: the key, the decision that removed
/// it, and what a 4.x user does next (empty when nothing more is needed).
const REMOVED: [(&str, &str, &str); 2] = [
    (
        "rust_type_reach",
        "AD-3426 and AD-4406: the analysis selects compiler facts. Only the operator can allow \
         the build with ARCHKEEL_ALLOW_BUILD=1. Delete the key",
        "",
    ),
    (
        "contract",
        "removed in 5.0: the contract tree is found from the root (the node files `.archkeel.json`); \
         archkeel.toml names a 4.x contract, and 5.0 uses a new contract format and refuses it. \
         Delete the key, then write the new contract by hand. If you need a migration path, \
         open an issue",
        crate::migration::MIGRATION_HINT,
    ),
];
/// A removed key is final: no contract scope repairs it, so its refusal carries no contract and
/// comes before the refusal that the contract is missing.
fn refuse_removed_keys(scan: &Table) -> Result<(), Refused> {
    if let Some((key, why, next)) = REMOVED.iter().find(|(key, ..)| scan.contains_key(*key)) {
        let next = if next.is_empty() {
            String::new()
        } else {
            format!("; {next}")
        };
        return Err(invalid(&format!(
            "RETIRED FORMAT: scan.{key} was removed; {why}{next}"
        )));
    }
    Ok(())
}

fn validate_keys(scan: &Table, only_scan: bool) -> Result<(), Refused> {
    if !only_scan {
        return Err(invalid("configuration must contain only [scan]"));
    }
    let known = |key: &String| REQUIRED.contains(&key.as_str()) || OPTIONAL.contains(&key.as_str());
    if !REQUIRED.iter().all(|key| scan.contains_key(*key)) || !scan.keys().all(known) {
        return Err(invalid(
            "[scan] requires roots, namespace, and contract; language, tsconfig, \
             collector_argv, collector_output_limit_bytes, collector_timeout_seconds, \
             bundler, assembly_manifest, assembly_page, exclude_test_sources, python, \
             import_roots_ambiguous and root are optional",
        ));
    }
    stated_root(scan)
}

/// Parse and check the configuration bytes. `name` is the file in the messages.
#[cfg(test)]
pub(crate) fn parse(payload: &[u8], name: &str, verification: bool) -> Result<Config, Rejected> {
    parse_with_defaults(payload, name, verification, None)
}

/// Validate a `[scan]` table into a typed `Config`.
fn from_table(scan: &Table, only_scan: bool, verification: bool) -> Result<Config, Rejected> {
    refuse_removed_keys(scan)?;
    let contract = verification.then(|| CONTRACT_FILE.to_owned());
    settings(scan, only_scan, &contract).map_err(|reason| Rejected {
        reason,
        contract: contract.clone(),
    })
}

fn settings(scan: &Table, only_scan: bool, contract: &Option<String>) -> Result<Config, Refused> {
    validate_keys(scan, only_scan)?;
    let profile = profile(scan)?;
    let python = python::target_version(scan, profile)?;
    let tsconfig = typescript::project_file(scan, profile)?;
    let bundler = typescript::bundler(scan, profile)?;
    let (assembly_manifest, assembly_page) = typescript::assembly_paths(scan, profile)?;
    collector_limits(scan)?;
    let roots = roots(scan)?;
    let (namespace, import_roots_ambiguous) = python::import_scope(scan, profile)?;
    let contract = contract.clone();
    let typescript_declarations = typescript::declarations_flag(scan, profile)?;
    let exclude_test_sources = match scan.get("exclude_test_sources") {
        None => contract.is_some(),
        Some(Value::Boolean(value)) => *value,
        Some(_) => return Err(invalid("scan.exclude_test_sources must be a boolean")),
    };
    if let Some(argv) = scan.get("collector_argv") {
        let first = match argv {
            Value::Array(items) => items.first().and_then(Value::as_str).unwrap_or_default(),
            _ => "",
        };
        return Err(Refused::Unsupported(
            "collector",
            format!("the run uses the configured collector {first}; the core runs only its own"),
        ));
    }
    Ok(Config {
        profile,
        roots,
        namespace,
        contract,
        tsconfig,
        bundler,
        assembly_manifest,
        assembly_page,
        exclude_test_sources,
        python,
        import_roots_ambiguous,
        typescript_declarations,
    })
}

/// `_language_settings`: absent means Python (AD-97).
fn profile(scan: &Table) -> Result<Profile, Refused> {
    let Some(value) = scan.get("language") else {
        return Ok(Profile::Python);
    };
    crate::config_scope::scan_profile(value.as_str().unwrap_or_default())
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
    let (scan, only_scan) = parse_raw_scan(payload, name)?;
    let Some(base) = defaults else {
        return from_table(&scan, only_scan, verification);
    };
    let contract = verification.then(|| CONTRACT_FILE.to_owned());
    check_raw_language(name, &scan, base).map_err(|reason| Rejected {
        reason,
        contract: contract.clone(),
    })?;
    let merged = merge_defaults(&scan, base);
    let effective = from_table(&merged, only_scan, verification)?;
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
    from_table(&table, true, verification)
}

fn merge_defaults(overrides: &Table, base: &DeclaredScan) -> Table {
    let mut table = overrides.clone();
    for (key, value) in [
        ("language", Value::String(base.language.as_str().to_owned())),
        (
            "roots",
            Value::Array(base.roots.iter().cloned().map(Value::String).collect()),
        ),
        ("namespace", Value::String(base.namespace.clone())),
    ] {
        table.entry(key).or_insert(value);
    }
    typescript::inherit_project_file(&mut table, &base.language);
    table
}

fn check_raw_language(name: &str, scan: &Table, base: &DeclaredScan) -> Result<(), Refused> {
    if let Some(Value::String(given)) = scan.get("language") {
        if given != base.language.as_str() {
            return Err(Refused::Invalid(format!(
                "{name} scan.language (\"{given}\") conflicts with .archkeel.json scan.language (\"{}\"): \
                 the contract owns measurement scope",
                base.language.as_str()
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
            base.language.as_str()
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
    typescript::check_declared_scope(name, effective, expected)
}

pub(crate) fn check_inputs(
    root: &Root,
    listing: &GitListing,
    config: &Config,
) -> Result<(), Refusal> {
    if config.contract.is_some() && !config.exclude_test_sources {
        return Err(refused(
            "config",
            "Verification checks production code only. Remove exclude_test_sources = false. Use Discovery to inspect tests.",
        ));
    }
    // A scan root that only an ignored path provides is no root of the run (#3013).
    let mut files = ProjectTree::new(root, listing)?;
    for relative in &config.roots {
        if !(files.is_dir(relative)? || files.is_file(relative)?) {
            return Err(refused(
                "config",
                format!("scan root is not a directory or file: {relative}"),
            ));
        }
    }
    typescript::check_inputs(root, config)
}
