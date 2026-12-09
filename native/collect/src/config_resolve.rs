// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Single effective configuration resolver: merge optional `archkeel.toml` overrides with
//! `.archkeel.json` `scan` declarations or deterministic single-language project evidence.
//!
//! An explicitly requested `--config` file or an existing invalid TOML file is always refused;
//! an ambiguous multi-language directory is never guessed.

use archkeel_facts::envelope::Profile;
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{
    DartSettings, PythonPhase, PythonSettings, Request, Resolver, RustSettings, Scope, Snapshot,
    TypeScriptSettings,
};

use crate::config::{self, Config};
use crate::config_scope::{self, DeclaredScan};
use crate::refusal::{refused, Refusal};
use crate::repository::{self, ContractFiles, Over, Root};

/// How the caller supplied the TOML configuration path.
#[derive(Clone, Copy, Debug)]
pub(crate) enum TomlSource<'a> {
    /// Explicitly named (or discovered on disk): missing, unreadable, or invalid TOML is refused.
    Explicit(&'a str),
    /// Default optional `archkeel.toml`: parsed strictly when present; resolved from contract
    /// `scan` or deterministic single-language project evidence only when truly absent.
    Optional(&'a str),
    /// Confirmed absent on disk: resolve from contract `scan` or deterministic project evidence.
    Absent,
}

/// Resolution failure that may still carry the root contract path for preflight validation.
pub(crate) enum ResolveError {
    Input(Refusal),
    Configuration {
        refusal: Refusal,
        contract: Option<ContractFiles>,
    },
}

impl From<Refusal> for ResolveError {
    fn from(refusal: Refusal) -> Self {
        Self::Input(refusal)
    }
}

/// Resolve the single effective `Config` for `base_dir` inside `root`.
/// `contract_budget` is `Some` only when a rejected config still needs to read `.archkeel.json`
/// for preflight contract error reporting; `prepare_part` already validated the contract tree.
pub(crate) fn resolve(
    root: &Root,
    base_dir: &str,
    toml: TomlSource<'_>,
    contract_scan: Option<&DeclaredScan>,
    verification: bool,
    contract_budget: Option<u64>,
) -> Result<Config, ResolveError> {
    match toml {
        TomlSource::Explicit(path) => {
            read_required_toml(root, path, contract_scan, verification, contract_budget)
        }
        TomlSource::Optional(path) => {
            check_safe_path(path)?;
            match root.read(path, repository::MAX_CONFIG_BYTES) {
                Ok(Some((_, payload))) => parse_payload(
                    root,
                    &payload,
                    path,
                    contract_scan,
                    verification,
                    contract_budget,
                ),
                Err(Over(_)) => Err(too_large(path)),
                Ok(None) if !root.absent(path) => {
                    Err(refused("config", format!("cannot read {path}")).into())
                }
                Ok(None) => resolve_without_toml(root, base_dir, contract_scan, verification),
            }
        }
        TomlSource::Absent => resolve_without_toml(root, base_dir, contract_scan, verification),
    }
}

fn read_required_toml(
    root: &Root,
    path: &str,
    contract_scan: Option<&DeclaredScan>,
    verification: bool,
    contract_budget: Option<u64>,
) -> Result<Config, ResolveError> {
    check_safe_path(path)?;
    match root.read(path, repository::MAX_CONFIG_BYTES) {
        Ok(Some((_, payload))) => parse_payload(
            root,
            &payload,
            path,
            contract_scan,
            verification,
            contract_budget,
        ),
        Ok(None) => Err(refused("config", format!("cannot read {path}")).into()),
        Err(Over(_)) => Err(too_large(path)),
    }
}

fn check_safe_path(path: &str) -> Result<(), ResolveError> {
    repository::safe_config(path).map_err(|refusal| ResolveError::Configuration {
        refusal,
        contract: None,
    })
}

fn too_large(path: &str) -> ResolveError {
    ResolveError::Configuration {
        refusal: refused("config", format!("{path} is too large")),
        contract: None,
    }
}

fn parse_payload(
    root: &Root,
    payload: &[u8],
    path: &str,
    contract_scan: Option<&DeclaredScan>,
    verification: bool,
    contract_budget: Option<u64>,
) -> Result<Config, ResolveError> {
    match config_scope::parse_with_defaults(payload, path, verification, contract_scan) {
        Ok(config) => Ok(config),
        Err(rejected) => Err(rejected_to_error(root, rejected, contract_budget)?),
    }
}

fn resolve_without_toml(
    root: &Root,
    base_dir: &str,
    contract_scan: Option<&DeclaredScan>,
    verification: bool,
) -> Result<Config, ResolveError> {
    let declared = match contract_scan {
        Some(scan) => scan.clone(),
        None => detect_single_language(root, base_dir)?,
    };
    match config_scope::from_declared(&declared, verification) {
        Ok(config) => Ok(config),
        Err(rejected) => Err(rejected_to_error(root, rejected, None)?),
    }
}

fn rejected_to_error(
    root: &Root,
    rejected: config::Rejected,
    contract_budget: Option<u64>,
) -> Result<ResolveError, ResolveError> {
    let refusal = match rejected.reason {
        config::Refused::Invalid(why) => refused("config", why),
        config::Refused::Unsupported(part, why) => refused(part, why),
    };
    let contract = rejected
        .contract
        .zip(contract_budget)
        .map(|(path, budget)| ContractFiles::read(root.clone(), path, budget))
        .transpose()?;
    Ok(ResolveError::Configuration { refusal, contract })
}

fn join_rel(base_dir: &str, child: &str) -> String {
    if base_dir.is_empty() || base_dir == "." {
        child.to_owned()
    } else {
        format!("{base_dir}/{child}")
    }
}

fn dir_or_dot(base_dir: &str) -> String {
    if base_dir.is_empty() {
        ".".to_owned()
    } else {
        base_dir.to_owned()
    }
}

fn fallback_namespace(root: &Root, base_dir: &str) -> String {
    let raw = if base_dir.is_empty() || base_dir == "." {
        root.path()
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("app")
    } else {
        base_dir.rsplit('/').next().unwrap_or("app")
    };
    sanitize_identifier(raw)
}

fn sanitize_identifier(raw: &str) -> String {
    let trimmed = raw.rsplit('/').next().unwrap_or(raw);
    let mut out = String::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        return "app".to_owned();
    }
    if trimmed.as_bytes()[0].is_ascii_digit() {
        format!("_{trimmed}")
    } else {
        trimmed.to_owned()
    }
}

/// Detect deterministic single-language project evidence in `base_dir`.
/// Refuses when zero languages match or when more than one language matches (never guesses).
fn detect_single_language(root: &Root, base_dir: &str) -> Result<DeclaredScan, Refusal> {
    let mut found: Vec<DeclaredScan> = Vec::new();
    if let Some(rust) = detect_rust(root, base_dir)? {
        found.push(rust);
    }
    if let Some(ts) = detect_typescript(root, base_dir)? {
        found.push(ts);
    }
    if let Some(dart) = detect_dart(root, base_dir)? {
        found.push(dart);
    }
    if let Some(python) = detect_python(root, base_dir)? {
        found.push(python);
    }
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err(refused(
            "config",
            "cannot read archkeel.toml: no archkeel.toml, no contract scan, and no deterministic single-language project found",
        )),
        _ => {
            let languages: Vec<&str> = found.iter().map(|item| item.language.as_str()).collect();
            Err(refused(
                "config",
                format!(
                    "ambiguous project layout ({}): declare scan in .archkeel.json or provide archkeel.toml",
                    languages.join(", ")
                ),
            ))
        }
    }
}

fn detect_rust(root: &Root, base_dir: &str) -> Result<Option<DeclaredScan>, Refusal> {
    let manifest = join_rel(base_dir, "Cargo.toml");
    let Ok(Some((_, bytes))) = root.read(&manifest, repository::MAX_CONFIG_BYTES) else {
        return Ok(None);
    };
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| refused("config", format!("invalid {manifest}: not UTF-8")))?;
    let table: toml::Table = text
        .parse()
        .map_err(|error| refused("config", format!("invalid {manifest}: {error}")))?;
    let namespace = table
        .get("package")
        .and_then(toml::Value::as_table)
        .and_then(|pkg| pkg.get("name"))
        .and_then(toml::Value::as_str)
        .map(sanitize_identifier)
        .or_else(|| {
            table
                .contains_key("workspace")
                .then(|| fallback_namespace(root, base_dir))
        });
    let Some(namespace) = namespace else {
        return Ok(None);
    };
    Ok(Some(DeclaredScan {
        language: "rust".to_owned(),
        roots: vec![dir_or_dot(base_dir)],
        namespace,
        tsconfig: None,
    }))
}

fn detect_typescript(root: &Root, base_dir: &str) -> Result<Option<DeclaredScan>, Refusal> {
    let tsconfig = join_rel(base_dir, "tsconfig.json");
    if !root.is_file(&tsconfig) {
        return Ok(None);
    }
    let package_name = root
        .read(
            &join_rel(base_dir, "package.json"),
            repository::MAX_CONFIG_BYTES,
        )
        .ok()
        .flatten()
        .and_then(|(_, bytes)| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|doc| doc.get("name")?.as_str().map(sanitize_identifier));
    let namespace = package_name.unwrap_or_else(|| fallback_namespace(root, base_dir));
    let src = join_rel(base_dir, "src");
    let scan_root = if root.is_dir_or_file(&src, false) {
        src
    } else {
        dir_or_dot(base_dir)
    };
    Ok(Some(DeclaredScan {
        language: "typescript".to_owned(),
        roots: vec![scan_root],
        namespace,
        tsconfig: Some(tsconfig),
    }))
}

fn detect_dart(root: &Root, base_dir: &str) -> Result<Option<DeclaredScan>, Refusal> {
    let pubspec = join_rel(base_dir, "pubspec.yaml");
    let Ok(Some((_, bytes))) = root.read(&pubspec, repository::MAX_CONFIG_BYTES) else {
        return Ok(None);
    };
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| refused("config", format!("invalid {pubspec}: not UTF-8")))?;
    let name = text.lines().find_map(|line| {
        let rest = line.strip_prefix("name:")?;
        let trimmed = rest.trim().trim_matches(|c| c == '"' || c == '\'');
        (!trimmed.is_empty()).then(|| sanitize_identifier(trimmed))
    });
    let Some(namespace) = name else {
        return Ok(None);
    };
    let lib = join_rel(base_dir, "lib");
    let scan_root = if root.is_dir_or_file(&lib, false) {
        lib
    } else {
        dir_or_dot(base_dir)
    };
    Ok(Some(DeclaredScan {
        language: "dart".to_owned(),
        roots: vec![scan_root],
        namespace,
        tsconfig: None,
    }))
}

fn detect_python(root: &Root, base_dir: &str) -> Result<Option<DeclaredScan>, Refusal> {
    let has_manifest = root.is_file(&join_rel(base_dir, "pyproject.toml"))
        || root.is_file(&join_rel(base_dir, "setup.py"));
    if !has_manifest {
        return Ok(None);
    }
    let src = join_rel(base_dir, "src");
    let (scan_root, packages) = if root.is_dir_or_file(&src, false) {
        let pkgs = regular_python_packages(root, &src);
        if !pkgs.is_empty() {
            (src, pkgs)
        } else {
            (
                dir_or_dot(base_dir),
                regular_python_packages(root, &dir_or_dot(base_dir)),
            )
        }
    } else {
        (
            dir_or_dot(base_dir),
            regular_python_packages(root, &dir_or_dot(base_dir)),
        )
    };
    if packages.is_empty() {
        return Ok(None);
    }
    let namespace = if packages.len() == 1 {
        packages[0].clone()
    } else {
        String::new()
    };
    Ok(Some(DeclaredScan {
        language: "python".to_owned(),
        roots: vec![scan_root],
        namespace,
        tsconfig: None,
    }))
}

const IGNORED_DIRS: [&str; 10] = [
    ".git",
    ".venv",
    "venv",
    "node_modules",
    "target",
    "build",
    "dist",
    "test",
    "tests",
    "__tests__",
];

fn regular_python_packages(root: &Root, dir: &str) -> Vec<String> {
    let Some(listing) = root.names_of(dir) else {
        return Vec::new();
    };
    listing
        .lines()
        .filter(|name| {
            !name.is_empty()
                && !name.starts_with('.')
                && !IGNORED_DIRS.contains(name)
                && is_python_identifier(name)
                && root.is_file(&join_rel(dir, &format!("{name}/__init__.py")))
        })
        .map(str::to_owned)
        .collect()
}

fn is_python_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

/// Map a collector profile to its language enum.
pub(crate) fn language(profile: Profile) -> archkeel_facts::language::Language {
    use archkeel_facts::language::Language;
    match profile {
        Profile::Python => Language::Python,
        Profile::Dart => Language::Dart,
        Profile::TypeScript => Language::TypeScript,
        Profile::Rust => Language::Rust,
    }
}

/// Build the collection request and its scope from the verified snapshot and configuration.
pub(crate) fn request(snapshot: Snapshot, config: &Config) -> Request {
    let version = match (config.profile, config.exclude_test_sources) {
        (Profile::Python, _) => Version::V10,
        (_, true) => Version::V9,
        (_, false) => Version::V8,
    };
    let resolver = match config.profile {
        Profile::Rust => Resolver::Rust(RustSettings {}),
        Profile::Python => Resolver::Python(PythonSettings {
            phase: PythonPhase::Imports,
            import_roots_ambiguous: config.import_roots_ambiguous,
            python: config.python.clone(),
            interpreter: None,
        }),
        Profile::Dart => Resolver::Dart(DartSettings {}),
        Profile::TypeScript => Resolver::TypeScript(TypeScriptSettings {
            tsconfig: config.tsconfig.clone(),
            bundler: config.bundler,
            assembly: config
                .assembly_manifest
                .as_ref()
                .zip(config.assembly_page.as_ref())
                .map(
                    |(manifest, page)| archkeel_facts::request::TypeScriptAssembly {
                        manifest: manifest.clone(),
                        page: page.clone(),
                    },
                ),
        }),
    };
    Request {
        protocol_version: version,
        snapshot,
        scope: Scope {
            roots: config.roots.clone(),
            namespace: config.namespace.clone(),
            exclude_test_sources: version
                .has_test_scope()
                .then_some(config.exclude_test_sources),
        },
        resolver,
    }
}
