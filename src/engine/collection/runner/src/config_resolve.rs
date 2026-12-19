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
    DartSettings, PythonPhase, PythonSettings, Request, Resolver, RustSettings, Scope, SourceInput,
    TypeScriptSettings,
};

use crate::config::{self, Config};
use crate::config_scope::{self, DeclaredScan};
use crate::project_detect;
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

/// Single authoritative standalone-project detector shared with Core part discovery (OD-4).
pub(crate) fn standalone_project_roots(
    base_dir: &str,
    part_id: &str,
    directories: Option<&repository::ContractDirectories>,
) -> Result<Option<Vec<String>>, String> {
    project_detect::standalone_project_roots(base_dir, part_id, directories)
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

pub(super) fn resolve_without_toml(
    root: &Root,
    base_dir: &str,
    contract_scan: Option<&DeclaredScan>,
    verification: bool,
) -> Result<Config, ResolveError> {
    let declared = match contract_scan {
        Some(scan) => scan.clone(),
        None => {
            let mut cargo = crate::cargo_metadata::CargoMetadata::new();
            project_detect::detect_single_language(root, &mut cargo, base_dir)?
        }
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

/// Build the collection request and its scope from the verified source input and configuration.
pub(crate) fn request(source_input: SourceInput, config: &Config) -> Request {
    let version = match (config.profile, config.exclude_test_sources) {
        (Profile::Python, _) => Version::V19,
        (_, true) => Version::V18,
        (_, false) => Version::V17,
    };
    let resolver = match config.profile {
        Profile::Rust => Resolver::Rust(RustSettings::default()),
        Profile::Python => Resolver::Python(PythonSettings {
            code_index: false,
            phase: PythonPhase::Imports,
            import_roots_ambiguous: config.import_roots_ambiguous,
            python: config.python.clone(),
            interpreter: None,
        }),
        Profile::Dart => Resolver::Dart(DartSettings {}),
        Profile::TypeScript => Resolver::TypeScript(TypeScriptSettings {
            test_sources: None,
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
        source: source_input,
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

/// Add only files that Git and the language profile identify as test sources.
pub(crate) fn code_index_sources(
    root: &Root,
    config: &mut Config,
    part_dir: &str,
    project_dirs: &std::collections::BTreeSet<String>,
    producer: &mut crate::producer::Plan,
) -> Result<Vec<String>, Refusal> {
    let typescript = match config.profile {
        Profile::Python => false,
        Profile::TypeScript => true,
        // Cargo's targets and the Rust module tree own Rust's source set.
        Profile::Rust | Profile::Dart => return Ok(Vec::new()),
    };
    let listing = crate::git::files(root.path(), &[], &[])
        .map_err(|why| refused("collector", format!("cannot list test sources: {why}")))?;
    if !listing.status.success() {
        return Err(refused("collector", "cannot list test sources with Git"));
    }
    let listing = String::from_utf8(listing.stdout)
        .map_err(|_| refused("collector", "a Git source path is not UTF-8"))?;
    let scope_dir = if part_dir.is_empty() { "." } else { part_dir };
    let sources: Vec<String> = listing
        .split('\0')
        .filter(|file| archkeel_source::paths::within(scope_dir, file))
        .filter(|file| {
            if typescript {
                archkeel_typescript_collector::is_test_source(file)
            } else {
                archkeel_python_collector::is_test_source(file)
            }
        })
        // Expand only the nearest project. Keep the explicit production roots intact.
        .filter(|file| {
            std::path::Path::new(file)
                .ancestors()
                .skip(1)
                .filter_map(std::path::Path::to_str)
                .find(|dir| project_dirs.contains(*dir))
                .is_none_or(|owner| owner == part_dir)
        })
        .filter(|file| !root.absent(file))
        .map(str::to_owned)
        .collect();
    let roots = &mut config.roots;
    let additional: Vec<String> = sources
        .iter()
        .filter(|file| {
            !roots.iter().any(|root| {
                archkeel_source::paths::within(&archkeel_source::paths::normpath(root), file)
            })
        })
        .cloned()
        .collect();
    roots.extend(additional);
    if typescript {
        producer.typescript_index(listing);
    }
    Ok(sources)
}

pub(crate) fn check_inputs(root: &Root, config: &Config) -> Result<(), Refusal> {
    if config.contract.is_some() && !config.exclude_test_sources {
        return Err(refused(
            "config",
            "Verification checks production code only. Remove exclude_test_sources = false. Use Discovery to inspect tests.",
        ));
    }
    for relative in &config.roots {
        if !root.is_dir_or_file(relative, true) {
            return Err(refused(
                "config",
                format!("scan root is not a directory or file: {relative}"),
            ));
        }
    }
    if config.profile == Profile::TypeScript && !root.is_file(&config.tsconfig) {
        return Err(refused(
            "config",
            format!("scan TypeScript config is not a file: {}", config.tsconfig),
        ));
    }
    Ok(())
}
