// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Single authoritative standalone-project manifest detector (OD-4).
//!
//! Both optional-TOML configuration resolution (`config_resolve`) and Core part discovery (`part`)
//! use the same detectors. Only Discovery may admit independent scopes in one directory.

use crate::config_scope::DeclaredScan;
use crate::producers::interface::{DetectedProject, DetectionInput, DirManifest};
use crate::producers::project_files::{join_rel, ProjectTree, IGNORED_DIRS};
use crate::producers::Detection;
use crate::producers::{detect, registered};
use crate::refusal::{no_single_project, ProjectFailure, Refusal, RefusalKind};
use crate::repository::ContractDirectories;
use archkeel_facts::envelope::Profile;
use std::collections::{BTreeMap, BTreeSet};

/// Detect whether `base_dir` holds a single unambiguous standalone project manifest and return
/// its repository-relative owned source roots (`None` when no standalone project is present).
/// An ambiguous layout names no single project; any other refusal concerns the contract part.
pub(crate) fn standalone_project_roots(
    base_dir: &str,
    part_id: &str,
    directories: Option<&ContractDirectories>,
) -> Result<Option<Vec<String>>, Refusal> {
    let unusable = |refusal: Refusal| Refusal::contract(refusal.to_string());
    let Some(directories) = directories else {
        // Callers without a `ContractDirectories` handle (in-memory `TreeReader` contract tests)
        // must check for `Cargo.toml` themselves and fail closed; `core/src/part.rs` does so.
        return Ok(None);
    };
    let mut detection = Detection::default();
    let display_dir = if base_dir.is_empty() { "." } else { base_dir };
    let listing = directories.listing().map_err(unusable)?;
    let mut files = ProjectTree::new(directories.root(), listing).map_err(unusable)?;
    match probe_standalone(&mut files, &mut detection, base_dir).map_err(unusable)? {
        StandaloneMatch::None => Ok(None),
        StandaloneMatch::One(project) => Ok(Some(project.owned_roots)),
        StandaloneMatch::Ambiguous(languages) => Err(Refusal::no_single_project(format!(
            "part {part_id} in {display_dir} has an ambiguous project layout ({}); declare scan in .archkeel.json or provide archkeel.toml",
            languages.join(", ")
        ))),
    }
}

/// Detect deterministic single-language project evidence in `base_dir`.
/// Refuses when zero languages match or when more than one language matches (never guesses).
pub(crate) fn detect_single_language(
    files: &mut ProjectTree<'_>,
    detection: &mut Detection,
    base_dir: &str,
) -> Result<DeclaredScan, Refusal> {
    one_project(files, detection, base_dir)?.ok_or_else(no_project)
}

fn no_project() -> Refusal {
    no_single_project("cannot read archkeel.toml: no archkeel.toml, no contract scan, and no deterministic single-language project found")
}

fn one_project(
    files: &mut ProjectTree<'_>,
    detection: &mut Detection,
    base_dir: &str,
) -> Result<Option<DeclaredScan>, Refusal> {
    match probe_standalone(files, detection, base_dir)? {
        StandaloneMatch::None => Ok(None),
        StandaloneMatch::One(project) => Ok(Some(project.scan)),
        StandaloneMatch::Ambiguous(languages) => Err(no_single_project(format!(
            "ambiguous project layout ({}) in {base_dir}: declare scan in .archkeel.json or provide archkeel.toml",
            languages.join(", ")
        ))),
    }
}

enum StandaloneMatch {
    None,
    One(DetectedProject),
    Ambiguous(Vec<&'static str>),
}

fn probe_standalone(
    files: &mut ProjectTree<'_>,
    detection: &mut Detection,
    base_dir: &str,
) -> Result<StandaloneMatch, Refusal> {
    let detectors = detectors();
    let mut errors = Vec::new();
    let mut found = probe_directory(
        files,
        detection,
        base_dir,
        &detectors,
        Purpose::Standalone {
            errors: &mut errors,
        },
    )?;
    let total = found.len() + errors.len();
    if total == 0 {
        return Ok(StandaloneMatch::None);
    }
    if total == 1 {
        return match (found.pop(), errors.pop()) {
            (Some(project), _) => Ok(StandaloneMatch::One(project)),
            (_, Some((_, error))) => Err(error),
            (None, None) => Ok(StandaloneMatch::None),
        };
    }
    // Report every matching ecosystem even when one manifest fails project-level parsing (e.g.,
    // an incomplete Cargo.toml beside tsconfig.json must be refused as ambiguous, not masked).
    let languages = detectors
        .into_iter()
        .filter_map(|profile| {
            let name = profile.language_name();
            (found
                .iter()
                .any(|item| item.scan.language.as_language() == profile.language())
                || errors.iter().any(|(failed, _)| *failed == profile))
            .then_some(name)
        })
        .collect();
    Ok(StandaloneMatch::Ambiguous(languages))
}

enum Purpose<'a> {
    Standalone {
        errors: &'a mut Vec<(Profile, Refusal)>,
    },
    Discovery {
        manifests: &'a [&'a str],
        failures: &'a mut Vec<ProjectFailure>,
    },
}

impl Purpose<'_> {
    /// Only discovery can state why it did not use a declaration of a project that it opens.
    fn state_unused(&mut self, reason: Option<String>, manifest: String) {
        if let Purpose::Discovery { failures, .. } = self {
            failures.extend(reason.map(|reason| ProjectFailure {
                id: manifest.clone(),
                manifest,
                reason,
            }));
        }
    }
}

/// Discovery priority differs from the order of the profile catalogue.
fn detectors() -> Vec<Profile> {
    let mut profiles: Vec<_> = Profile::ALL
        .iter()
        .copied()
        .filter(|&profile| !registered(profile).manifests.is_empty())
        .collect();
    profiles.sort_by_key(|&profile| registered(profile).priority);
    profiles
}

fn probe_directory(
    files: &mut ProjectTree<'_>,
    detection: &mut Detection,
    base_dir: &str,
    detectors: &[Profile],
    mut purpose: Purpose<'_>,
) -> Result<Vec<DetectedProject>, Refusal> {
    let dir = if base_dir == "." { "" } else { base_dir };
    let mut found = Vec::new();
    for &profile in detectors {
        let reg = registered(profile);
        let candidates: Vec<&str> = match &purpose {
            Purpose::Standalone { .. } => reg.manifests.to_vec(),
            Purpose::Discovery { manifests, .. } => reg
                .manifests
                .iter()
                .copied()
                .filter(|name| manifests.contains(name))
                .chain(manifests.iter().copied().filter(|name| {
                    !reg.manifests.contains(name)
                        && reg
                            .dir_manifest
                            .is_some_and(|matcher| dir_matches(matcher, dir, name))
                }))
                .collect(),
        };
        for name in candidates {
            let path = join_rel(dir, name);
            if !files.is_file(&path)? {
                continue;
            }
            let result = detect(
                profile,
                files,
                detection,
                DetectionInput {
                    base_dir: dir,
                    manifest: &path,
                    discovery: matches!(purpose, Purpose::Discovery { .. }),
                },
            );
            match result {
                Ok(Some(mut project)) => {
                    purpose.state_unused(project.unused_declaration.take(), path);
                    found.push(project);
                }
                Ok(None) => {}
                Err(error) if error.kind == RefusalKind::Project => match &mut purpose {
                    Purpose::Standalone { errors } => errors.push((profile, error)),
                    Purpose::Discovery { failures, .. } => failures.push(ProjectFailure {
                        id: path.clone(),
                        manifest: path,
                        reason: error.reason,
                    }),
                },
                Err(error) => return Err(error),
            }
            break;
        }
    }
    Ok(found)
}

fn dir_matches(matcher: DirManifest, dir: &str, name: &str) -> bool {
    match matcher {
        DirManifest::JvmModule => crate::producers::jvm_layout::is_module_file(dir, name),
    }
}

#[cfg(test)]
#[path = "../tests/unit/project_detect_tests.rs"]
mod tests;

/// Git supplies the candidate manifests. The shared detectors interpret them in priority order.
pub(super) fn discovery_projects(
    files: &mut ProjectTree<'_>,
    detection: &mut Detection,
    failures: &mut Vec<ProjectFailure>,
) -> Result<Vec<(String, String, DeclaredScan)>, Refusal> {
    let detectors = detectors();
    let names: BTreeSet<&str> = detectors
        .iter()
        .flat_map(|&profile| registered(profile).manifests)
        .copied()
        .collect();
    let listing = files.listing()?;
    let mut dirs: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for path in listing.paths().iter().map(String::as_str) {
        let (dir, manifest) = path.rsplit_once('/').unwrap_or((".", path));
        if (names.contains(manifest)
            || detectors
                .iter()
                .filter_map(|&p| registered(p).dir_manifest)
                .any(|matcher| dir_matches(matcher, dir, manifest)))
            && !dir
                .split('/')
                .any(|name| IGNORED_DIRS.contains(&name) || name == "fixtures")
        {
            dirs.entry(dir).or_default().push(manifest);
        }
    }
    let mut projects = Vec::new();
    for (dir, manifests) in dirs {
        let purpose = Purpose::Discovery {
            manifests: &manifests,
            failures,
        };
        for project in probe_directory(files, detection, dir, &detectors, purpose)? {
            projects.push((dir.to_owned(), project.manifest, project.scan));
        }
    }
    if projects.is_empty() && failures.is_empty() {
        return Err(no_project());
    }
    Ok(projects)
}
