// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Single effective configuration resolver: merge optional `archkeel.toml` overrides with
//! `.archkeel.json` `scan` declarations or deterministic single-language project evidence.
//!
//! An explicitly requested `--config` file or an existing invalid TOML file is always refused;
//! an ambiguous multi-language directory is never guessed.

use archkeel_facts::request::{Request, Scope, SourceInput};

use crate::config::{self, Config};
use crate::config_scope::DeclaredScan;
use crate::git::GitListing;
use crate::producers::project_files::ProjectTree;
use crate::producers::settings;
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
    listing: &GitListing,
    base_dir: &str,
    toml: TomlSource<'_>,
    contract_scan: Option<&DeclaredScan>,
    verification: bool,
    contract_budget: Option<u64>,
) -> Result<Config, ResolveError> {
    match toml {
        TomlSource::Explicit(path) => read_required_toml(
            root,
            listing,
            path,
            contract_scan,
            verification,
            contract_budget,
        ),
        TomlSource::Optional(path) => {
            check_safe_path(path)?;
            match root.read(path, repository::MAX_CONFIG_BYTES) {
                Ok(Some((_, payload))) => parse_payload(
                    root,
                    listing,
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
                Ok(None) => {
                    resolve_without_toml(root, listing, base_dir, contract_scan, verification)
                }
            }
        }
        TomlSource::Absent => {
            resolve_without_toml(root, listing, base_dir, contract_scan, verification)
        }
    }
}

/// Single authoritative standalone-project detector shared with Core part discovery (OD-4).
pub(crate) fn standalone_project_roots(
    base_dir: &str,
    part_id: &str,
    directories: Option<&repository::ContractDirectories>,
) -> Result<Option<Vec<String>>, Refusal> {
    project_detect::standalone_project_roots(base_dir, part_id, directories)
}

fn read_required_toml(
    root: &Root,
    listing: &GitListing,
    path: &str,
    contract_scan: Option<&DeclaredScan>,
    verification: bool,
    contract_budget: Option<u64>,
) -> Result<Config, ResolveError> {
    check_safe_path(path)?;
    match root.read(path, repository::MAX_CONFIG_BYTES) {
        Ok(Some((_, payload))) => parse_payload(
            root,
            listing,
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
    listing: &GitListing,
    payload: &[u8],
    path: &str,
    contract_scan: Option<&DeclaredScan>,
    verification: bool,
    contract_budget: Option<u64>,
) -> Result<Config, ResolveError> {
    match settings::parse_with_defaults(payload, path, verification, contract_scan) {
        Ok(config) => Ok(config),
        Err(rejected) => Err(rejected_to_error(root, listing, rejected, contract_budget)?),
    }
}

pub(super) fn resolve_without_toml(
    root: &Root,
    listing: &GitListing,
    base_dir: &str,
    contract_scan: Option<&DeclaredScan>,
    verification: bool,
) -> Result<Config, ResolveError> {
    let declared = match contract_scan {
        Some(scan) => scan.clone(),
        None => {
            let mut detection = crate::producers::Detection::default();
            let mut files = ProjectTree::new(root, listing)?;
            project_detect::detect_single_language(&mut files, &mut detection, base_dir)?
        }
    };
    match settings::from_declared(&declared, verification) {
        Ok(config) => Ok(config),
        Err(rejected) => Err(rejected_to_error(root, listing, rejected, None)?),
    }
}

fn rejected_to_error(
    root: &Root,
    listing: &GitListing,
    rejected: config::Rejected,
    contract_budget: Option<u64>,
) -> Result<ResolveError, ResolveError> {
    let refusal = rejected.reason.refusal();
    let contract = rejected
        .contract
        .zip(contract_budget)
        .map(|(path, budget)| ContractFiles::read(root.clone(), path, budget, listing.clone()))
        .transpose()?;
    Ok(ResolveError::Configuration { refusal, contract })
}

/// Build the collection request and its scope from the verified source input and configuration.
pub(crate) fn request(source_input: SourceInput, config: &Config) -> Request {
    let (version, resolver) = crate::producers::configure(config);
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
    listing: &GitListing,
    producer: &mut crate::producers::Plan,
) -> Result<Vec<String>, Refusal> {
    let Some(tests) = crate::producers::registered(config.profile).tests else {
        return Ok(Vec::new());
    };
    let scope_dir = if part_dir.is_empty() { "." } else { part_dir };
    let sources: Vec<String> = listing
        .paths()
        .iter()
        .map(String::as_str)
        .filter(|file| archkeel_source::paths::within(scope_dir, file))
        .filter(|file| tests.contains(file))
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
    producer.keep_listing(listing.clone());
    Ok(sources)
}
