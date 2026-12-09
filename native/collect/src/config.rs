// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The `[scan]` table of the repository configuration, read as `cli/config.py::parse_config`
//! reads it (AD-406). The core reads the file itself; the shell gives only its location.
//!
//! Each check of the Python parser that decides a field of the collection request is here, with
//! the same result. A configuration that the Python parser refuses is refused here too, by name.
//! A rejection keeps the contract path when it can be read from the configuration.

use archkeel_facts::envelope::Profile;
use toml::{Table, Value};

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
/// The keys that an earlier release read. Each is refused by name, with the decision that removed it.
const REMOVED: [(&str, &str); 2] = [
    (
        "rust_type_reach",
        "AD-3426: the rules of the contract derive the need for compiler facts and the operator allows \
         the build with ARCHKEEL_ALLOW_BUILD=1; delete the key",
    ),
    (
        "contract",
        "removed in 5.0: the contract tree is found from the root (the node files `.archkeel.json`); \
         delete the key",
    ),
];
/// The root node of the contract tree. A scan that verifies reads the tree from the repository root; the
/// contract crate names the same file (`NODE_FILE`, held equal by a test of the core).
pub const CONTRACT_FILE: &str = ".archkeel.json";
/// The characters that `_path` refuses: NUL, backslash, colon and the glob tokens.
const UNSAFE: [char; 10] = ['\0', '\\', ':', '*', '?', '[', ']', '{', '}', '!'];
/// `threading.TIMEOUT_MAX` on the 64-bit platforms of the wheel.
const TIMEOUT_MAX: i64 = 9_223_372_036;
/// `facts_codec.MAX_RESPONSE_LIMIT_BYTES`.
const MAX_RESPONSE_LIMIT_BYTES: i64 = 1 << 32;

/// Why the configuration gives no collection request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    /// The Python parser refuses it too.
    Invalid(String),
    /// Valid, but the in-process path does not run it yet: the part and why.
    Unsupported(&'static str, String),
}

#[derive(Debug)]
pub(crate) struct Rejected {
    pub(crate) reason: Refused,
    pub(crate) contract: Option<String>,
}

impl From<Refused> for Rejected {
    fn from(reason: Refused) -> Self {
        Self {
            reason,
            contract: None,
        }
    }
}

/// The settings of a linked scan, as `ScanConfig` holds them.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Config {
    pub profile: Profile,
    pub roots: Vec<String>,
    pub namespace: String,
    pub contract: Option<String>,
    pub tsconfig: String,
    pub bundler: bool,
    pub assembly_manifest: Option<String>,
    pub assembly_page: Option<String>,
    pub exclude_test_sources: bool,
    pub python: Option<String>,
    pub import_roots_ambiguous: bool,
    pub typescript_declarations: bool,
}

fn invalid(text: &str) -> Refused {
    Refused::Invalid(text.to_owned())
}

/// Scan settings declared in a contract node or derived from deterministic project evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DeclaredScan {
    pub(crate) language: String,
    pub(crate) roots: Vec<String>,
    pub(crate) namespace: String,
    pub(crate) tsconfig: Option<String>,
}

/// Parse and check the configuration bytes. `name` is the file in the messages.
#[cfg(test)]
pub(crate) fn parse(payload: &[u8], name: &str, verification: bool) -> Result<Config, Rejected> {
    parse_with_defaults(payload, name, verification, None)
}

/// Parse TOML configuration bytes, filling omitted `[scan]` scope fields from `defaults` when
/// `.archkeel.json` declares `scan` and `archkeel.toml` provides technical overrides.
pub(crate) fn parse_with_defaults(
    payload: &[u8],
    name: &str,
    verification: bool,
    defaults: Option<&DeclaredScan>,
) -> Result<Config, Rejected> {
    let text = std::str::from_utf8(payload)
        .map_err(|error| Refused::Invalid(format!("invalid {name}: {error}")))?;
    if text.trim_start().starts_with('{') {
        return Err(invalid(&format!(
            "RETIRED FORMAT: {name} is a JSON system document, which was removed in 5.0; the system is the contract \
             tree and each part has its own `archkeel.toml`. Run `archkeel init` or write the configuration as TOML"
        ))
        .into());
    }
    let raw = text
        .parse::<Table>()
        .map_err(|error| Refused::Invalid(format!("invalid {name}: {error}")))?;
    let Some(Value::Table(scan)) = raw.get("scan") else {
        return Err(invalid("configuration must contain only [scan]").into());
    };
    let merged;
    let effective = if let Some(base) = defaults {
        merged = merge_defaults(scan, base);
        &merged
    } else {
        scan
    };
    let contract = verification.then(|| CONTRACT_FILE.to_owned());
    settings(effective, raw.len() == 1, &contract).map_err(|reason| Rejected {
        reason,
        contract: contract.clone(),
    })
}

/// Build and validate a configuration directly from declared or inferred scan settings without
/// reading an `archkeel.toml` file.
pub(crate) fn from_declared(
    declared: &DeclaredScan,
    verification: bool,
) -> Result<Config, Rejected> {
    let table = merge_defaults(&Table::new(), declared);
    let contract = verification.then(|| CONTRACT_FILE.to_owned());
    settings(&table, true, &contract).map_err(|reason| Rejected {
        reason,
        contract: contract.clone(),
    })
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

fn settings(scan: &Table, only_scan: bool, contract: &Option<String>) -> Result<Config, Refused> {
    if !only_scan {
        return Err(invalid("configuration must contain only [scan]"));
    }
    if let Some((key, why)) = REMOVED.iter().find(|(key, _)| scan.contains_key(*key)) {
        return Err(invalid(&format!(
            "RETIRED FORMAT: scan.{key} was removed; {why}"
        )));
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
    stated_root(scan)?;
    let language = language(scan)?;
    let python = match scan.get("python") {
        None => None,
        Some(Value::String(value)) if language == "python" => Some(value.clone()),
        Some(_) => {
            return Err(invalid(
                "scan.python must be a Python target version string",
            ))
        }
    };
    let tsconfig = match scan.get("tsconfig") {
        None => "tsconfig.json".to_owned(),
        Some(_) if language != "typescript" => {
            return Err(invalid(
                "scan.tsconfig is only valid when scan.language is typescript",
            ))
        }
        Some(value) => safe_path(value, "scan.tsconfig", false)?,
    };
    let bundler = flag(scan, "bundler", "scan.bundler must be a boolean")?;
    if scan.contains_key("bundler") && language != "typescript" {
        return Err(invalid(
            "scan.bundler is only valid when scan.language is typescript",
        ));
    }
    let (assembly_manifest, assembly_page) = assembly_paths(scan, language)?;
    collector_limits(scan)?;
    let roots = roots(scan)?;
    let namespace = namespace(scan, language == "python")?;
    let import_roots_ambiguous = ambiguous_roots(scan, language, &namespace)?;
    let contract = contract.clone();
    let typescript_declarations = declarations_flag(scan, language)?;
    let exclude_test_sources = flag(
        scan,
        "exclude_test_sources",
        "scan.exclude_test_sources must be a boolean",
    )?;
    let profile = match language {
        "typescript" => Profile::TypeScript,
        "rust" => Profile::Rust,
        "python" => Profile::Python,
        "dart" => Profile::Dart,
        _ => {
            // AD-406: each other profile stays on stage 1 by name.
            return Err(Refused::Unsupported(
                "profile",
                format!("the profile {language} has no collector in the core process yet"),
            ));
        }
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

fn assembly_paths(
    scan: &Table,
    language: &str,
) -> Result<(Option<String>, Option<String>), Refused> {
    let manifest = scan
        .get("assembly_manifest")
        .map(|value| safe_path(value, "scan.assembly_manifest", false))
        .transpose()?;
    let page = scan
        .get("assembly_page")
        .map(|value| safe_path(value, "scan.assembly_page", false))
        .transpose()?;
    if manifest.is_some() != page.is_some() || (manifest.is_some() && language != "typescript") {
        return Err(invalid(
            "scan.assembly_manifest and scan.assembly_page require a TypeScript scan",
        ));
    }
    Ok((manifest, page))
}

fn declarations_flag(scan: &Table, language: &str) -> Result<bool, Refused> {
    let asked = flag(
        scan,
        "typescript_declarations",
        "scan.typescript_declarations must be a boolean",
    )?;
    if asked && language != "typescript" {
        return Err(invalid(
            "scan.typescript_declarations is only valid when scan.language is typescript",
        ));
    }
    Ok(asked)
}

fn ambiguous_roots(scan: &Table, language: &str, namespace: &str) -> Result<bool, Refused> {
    let ambiguous = flag(
        scan,
        "import_roots_ambiguous",
        "scan.import_roots_ambiguous must be a boolean",
    )?;
    if scan.contains_key("import_roots_ambiguous")
        && (language != "python" || !namespace.is_empty())
    {
        return Err(invalid(
            "scan.import_roots_ambiguous needs Python import roots",
        ));
    }
    Ok(ambiguous)
}

/// `_language_settings`: absent means Python (AD-97).
fn language(scan: &Table) -> Result<&str, Refused> {
    match scan.get("language") {
        None => Ok("python"),
        Some(Value::String(text))
            if matches!(text.as_str(), "python" | "dart" | "typescript" | "rust") =>
        {
            Ok(text.as_str())
        }
        Some(_) => Err(invalid(
            "scan.language must be \"python\", \"dart\", \"typescript\", or \"rust\"",
        )),
    }
}

/// A Boolean field: absent is false, and a value that is not a Boolean is refused.
fn flag(scan: &Table, key: &str, message: &str) -> Result<bool, Refused> {
    match scan.get(key) {
        None => Ok(false),
        Some(Value::Boolean(value)) => Ok(*value),
        Some(_) => Err(invalid(message)),
    }
}

/// `_collector_settings` and `_collector_timeout`: the limits of a subprocess collector. They do
/// not change the request, so the core only checks them as the Python parser does.
fn collector_limits(scan: &Table) -> Result<(), Refused> {
    if let Some(value) = scan.get("collector_output_limit_bytes") {
        match value {
            Value::Integer(limit) if (1..=MAX_RESPONSE_LIMIT_BYTES).contains(limit) => {}
            _ => {
                return Err(Refused::Invalid(format!(
                    "scan.collector_output_limit_bytes must be a positive integer no greater \
                     than {MAX_RESPONSE_LIMIT_BYTES} bytes"
                )))
            }
        }
    }
    if let Some(value) = scan.get("collector_timeout_seconds") {
        match value {
            Value::Integer(seconds) if (1..=TIMEOUT_MAX).contains(seconds) => {}
            _ => {
                return Err(Refused::Invalid(format!(
                    "scan.collector_timeout_seconds must be a positive integer no larger than \
                     {TIMEOUT_MAX}"
                )))
            }
        }
    }
    Ok(())
}

/// `_source_scope`: the roots, in their canonical POSIX form, without a repeat or an overlap.
fn roots(scan: &Table) -> Result<Vec<String>, Refused> {
    let items = match scan.get("roots") {
        Some(Value::Array(items)) if !items.is_empty() => items,
        _ => return Err(invalid("scan.roots must be a non-empty list")),
    };
    let mut roots: Vec<String> = Vec::with_capacity(items.len());
    for item in items {
        roots.push(posix(&safe_path(item, "scan.roots item", true)?));
    }
    for (at, current) in roots.iter().enumerate() {
        for other in roots.iter().skip(at.saturating_add(1)) {
            if current == other {
                return Err(invalid("scan.roots must not contain duplicates"));
            }
            if is_parent(current, other) || is_parent(other, current) {
                return Err(invalid("scan.roots must not overlap"));
            }
        }
    }
    Ok(roots)
}

/// `PurePosixPath(parent) in PurePosixPath(child).parents` for two canonical relative paths.
fn is_parent(parent: &str, child: &str) -> bool {
    parent == "." && child != "."
        || child
            .strip_prefix(parent)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// `_NAMESPACE`: an ASCII dotted namespace.
fn namespace(scan: &Table, python: bool) -> Result<String, Refused> {
    let message = "scan.namespace must be an ASCII dotted namespace";
    let Some(Value::String(text)) = scan.get("namespace") else {
        return Err(invalid(message));
    };
    let part = |part: &str| {
        let mut characters = part.chars();
        characters
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
            && characters.all(|next| next.is_ascii_alphanumeric() || next == '_')
    };
    if (python && text.is_empty()) || text.split('.').all(part) {
        Ok(text.clone())
    } else {
        Err(invalid(message))
    }
}

/// `_path`: a non-empty safe POSIX relative path. `allow_dot` admits `.`.
/// `scan.root` names a folder that holds this file: `.` or one or more `..` parts (AD-776). The
/// shell chooses the root from it; the core only checks its form.
fn stated_root(scan: &Table) -> Result<(), Refused> {
    match scan.get("root") {
        None => Ok(()),
        Some(Value::String(text)) if text == "." || text.split('/').all(|part| part == "..") => {
            Ok(())
        }
        Some(_) => Err(invalid(
            "scan.root must be \".\" or a path of \"..\" parts, such as \"../..\"",
        )),
    }
}

fn safe_path(value: &Value, field: &str, allow_dot: bool) -> Result<String, Refused> {
    let text = match value {
        Value::String(text) if !text.is_empty() => text,
        _ => {
            return Err(Refused::Invalid(format!(
                "{field} must be a non-empty string"
            )))
        }
    };
    let unsafe_text = text.contains(UNSAFE)
        || text.starts_with('/')
        || text.split('/').any(|part| part == "..")
        || (!allow_dot && text == ".");
    if unsafe_text {
        return Err(Refused::Invalid(format!(
            "{field} must be a safe POSIX relative path"
        )));
    }
    Ok(text.clone())
}

/// `PurePosixPath(value).as_posix()` of a relative path: no empty part, no `.` part, and `.`
/// for a path that has no other part.
fn posix(value: &str) -> String {
    let parts: Vec<&str> = value
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    }
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
