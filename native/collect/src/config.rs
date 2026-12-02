// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The `[scan]` table of the repository configuration, read as `cli/config.py::parse_config`
//! reads it (AD-406). The core reads the file itself; the shell gives only its location.
//!
//! Each check of the Python parser that decides a field of the collection request is here, with
//! the same result. A configuration that the Python parser refuses is refused here too, by name.
//! A configuration that the in-process path cannot run yet (another profile, a configured
//! collector) is an `Unsupported` part, so the shell keeps its stage 1 path for it.

use archkeel_facts::envelope::Profile;
use serde_json::json;
use std::time::Duration;
use toml::{Table, Value};

use crate::{
    build_allowed, built, git, read_config, refused, repository, request, root_of, test_features,
    Identity, Over, Refusal,
};

/// The fields that `[scan]` must have and may have (`_REQUIRED_SCAN`, `_OPTIONAL_SCAN`).
const REQUIRED: [&str; 3] = ["roots", "namespace", "contract"];
const OPTIONAL: [&str; 11] = [
    "language",
    "tsconfig",
    "collector_argv",
    "collector_output_limit_bytes",
    "collector_timeout_seconds",
    "bundler",
    "exclude_test_sources",
    "python",
    "import_roots_ambiguous",
    // AD-1047: the Rust scan asks for the compiler type-reach facts.
    "rust_type_reach",
    // AD-776: the folder of the scan root, from the folder of this file. The shell reads it.
    "root",
];
/// The characters that `_path` refuses: NUL, backslash, colon and the glob tokens.
const UNSAFE: [char; 10] = ['\0', '\\', ':', '*', '?', '[', ']', '{', '}', '!'];
/// `threading.TIMEOUT_MAX` on the 64-bit platforms of the wheel.
const TIMEOUT_MAX: i64 = 9_223_372_036;
/// `facts_codec.MAX_RESPONSE_LIMIT_BYTES`.
const MAX_RESPONSE_LIMIT_BYTES: i64 = 1 << 32;

/// Why the configuration gives no collection request.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    /// The Python parser refuses it too.
    Invalid(String),
    /// Valid, but the in-process path does not run it yet: the part and why.
    Unsupported(&'static str, String),
}

/// The settings of a linked scan, as `ScanConfig` holds them.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Config {
    pub profile: Profile,
    pub roots: Vec<String>,
    pub namespace: String,
    pub contract: String,
    pub tsconfig: String,
    pub bundler: bool,
    pub exclude_test_sources: bool,
    /// The config states `exclude_test_sources`, true or false: the Explorer default then does not apply.
    pub test_scope_set: bool,
    pub python: Option<String>,
    pub import_roots_ambiguous: bool,
    pub rust_type_reach: bool,
}

fn invalid(text: &str) -> Refused {
    Refused::Invalid(text.to_owned())
}

/// Parse and check the configuration bytes. `name` is the file in the messages.
pub(crate) fn parse(payload: &[u8], name: &str) -> Result<Config, Refused> {
    let text = std::str::from_utf8(payload)
        .map_err(|error| Refused::Invalid(format!("invalid {name}: {error}")))?;
    let raw = text
        .parse::<Table>()
        .map_err(|error| Refused::Invalid(format!("invalid {name}: {error}")))?;
    let scan = match (raw.len(), raw.get("scan")) {
        (1, Some(Value::Table(scan))) => scan,
        _ => return Err(invalid("configuration must contain only [scan]")),
    };
    let known = |key: &String| REQUIRED.contains(&key.as_str()) || OPTIONAL.contains(&key.as_str());
    if !REQUIRED.iter().all(|key| scan.contains_key(*key)) || !scan.keys().all(known) {
        return Err(invalid(
            "[scan] requires roots, namespace, and contract; language, tsconfig, \
             collector_argv, collector_output_limit_bytes, collector_timeout_seconds, \
             bundler, exclude_test_sources, python, import_roots_ambiguous and root are optional",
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
    collector_limits(scan)?;
    let roots = roots(scan)?;
    let namespace = namespace(scan, language == "python")?;
    let import_roots_ambiguous = ambiguous_roots(scan, language, &namespace)?;
    let contract = posix(&safe_path(
        scan.get("contract").unwrap_or(&Value::Boolean(false)),
        "scan.contract",
        false,
    )?);
    let rust_type_reach = type_reach_flag(scan, language)?;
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
        exclude_test_sources,
        test_scope_set: scan.contains_key("exclude_test_sources"),
        python,
        import_roots_ambiguous,
        rust_type_reach,
    })
}

fn type_reach_flag(scan: &Table, language: &str) -> Result<bool, Refused> {
    let asked = flag(
        scan,
        "rust_type_reach",
        "scan.rust_type_reach must be a boolean",
    )?;
    if asked && language != "rust" {
        return Err(invalid(
            "scan.rust_type_reach is only valid when scan.language is rust",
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

/// The configuration and contract read before the collector runs.
pub struct Prepared {
    pub(super) root: repository::Root,
    pub(super) config: Config,
    /// The repository path and bytes of the root contract.
    pub contract: (String, Vec<u8>),
    /// The selected collector profile.
    pub profile: Profile,
    /// Whether the scan announces compiler facts to the Rust collector.
    pub rust_facts_configured: bool,
    pub(super) request: serde_json::Value,
    pub(super) bytes: Vec<u8>,
    pub(super) implicit: bool,
    pub(super) prepared: Duration,
}

impl Prepared {
    /// Read a mounted contract through the same repository boundary as collection.
    pub fn read_inside(
        &self,
        reference: &str,
        budget: u64,
    ) -> Result<Option<(String, Vec<u8>)>, Over> {
        self.root.read(reference, budget)
    }
}

/// Read the configuration and contract without running a collector.
pub fn prepare(
    identity: &Identity<'_>,
    contract_budget: u64,
    clock: Option<&impl Fn() -> Duration>,
    explorer: bool,
) -> Result<Prepared, Refusal> {
    let started = clock.map(|now| now());
    built(test_features())?;
    let root = root_of(identity)?;
    let root_text = root
        .path()
        .to_str()
        .ok_or_else(|| refused("root", "the root is not UTF-8"))?;
    let mut config = read_config(&root, identity.config)?;
    // AD-1119: the Explorer leaves test sources out unless the config states the scope. `validate` and `report` keep tests.
    let implicit = explorer
        && !config.test_scope_set
        && matches!(config.profile, Profile::Python | Profile::TypeScript);
    config.exclude_test_sources |= implicit;
    let head = git::head(root.path()).map_err(|why| refused("git head", why))?;
    if let Some(claimed) = identity.git_head {
        if head != claimed {
            return Err(refused(
                "git head",
                format!("the shell names the commit {claimed}, and HEAD is {head}"),
            ));
        }
    }
    repository::survey(&root).map_err(|why| refused("work budget", why))?;
    let dirty = git::dirty(root.path()).map_err(|why| refused("dirty", why))?;
    if identity.dirty.is_some_and(|claimed| claimed != dirty) {
        return Err(refused("dirty", "the request differs from the repository"));
    }
    let derived = Identity {
        root: root_text,
        config: identity.config,
        discover_root: false,
        git_head: Some(&head),
        dirty: Some(dirty),
    };
    let mut request = request(&derived, &config);
    if let Some(target) = &config.python {
        request["resolver"]["python"] = json!(target);
    }
    let bytes =
        serde_json::to_vec(&request).map_err(|error| refused("request", error.to_string()))?;
    let prepared = clock
        .zip(started)
        .map_or(Duration::ZERO, |(now, start)| now() - start);
    let contract = match root.read(&config.contract, contract_budget) {
        Ok(Some((_, bytes))) => bytes,
        Ok(None) => return Err(refused("contract", "the core cannot read the contract")),
        Err(Over(path)) => {
            return Err(refused(
                "contract",
                format!("{path} holds more than {contract_budget} bytes"),
            ))
        }
    };
    Ok(Prepared {
        contract: (config.contract.clone(), contract),
        profile: config.profile,
        rust_facts_configured: config.rust_type_reach || build_allowed(),
        root,
        config,
        request,
        bytes,
        implicit,
        prepared,
    })
}
