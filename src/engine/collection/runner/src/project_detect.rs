// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Single authoritative standalone-project manifest detector (OD-4).
//!
//! Both optional-TOML configuration resolution (`config_resolve`) and Core part discovery (`part`)
//! use the same detectors. Only Discovery may admit independent scopes in one directory.

use crate::config_scope::DeclaredScan;
use crate::layouts::{join_rel, DetectedProject, ProjectFiles, IGNORED_DIRS};
use crate::producers::Detection;
use crate::producers::{detect, registered};
use crate::refusal::{refused, ProjectFailure, Refusal, RefusalKind};
use crate::repository::{self, ContractDirectories, Root};
use archkeel_facts::envelope::Profile;
use std::collections::BTreeMap;

fn entry_type(root: &Root, path: &str) -> Result<Option<std::fs::FileType>, Refusal> {
    match root.contained(path) {
        Some(target) => target
            .metadata()
            .map(|m| Some(m.file_type()))
            .map_err(|_| refused("config", format!("cannot inspect {path}"))),
        None if root.absent(path) => Ok(None),
        None => Err(refused("config", format!("cannot inspect {path}"))),
    }
}

impl ProjectFiles for Root {
    fn root_name(&self) -> Option<&str> {
        self.path().file_name().and_then(|name| name.to_str())
    }

    fn read_file(&self, path: &str) -> Result<Option<Vec<u8>>, Refusal> {
        match self.read(path, repository::MAX_CONFIG_BYTES) {
            Ok(Some((_, bytes))) => Ok(Some(bytes)),
            Ok(None) if self.absent(path) => Ok(None),
            Ok(None) => Err(refused("config", format!("cannot read {path}"))),
            Err(repository::Over(_)) => Err(refused("config", format!("{path} is too large"))),
        }
    }

    fn is_file(&self, path: &str) -> Result<bool, Refusal> {
        Ok(entry_type(self, path)?.is_some_and(|kind| kind.is_file()))
    }

    fn is_dir(&self, path: &str) -> Result<bool, Refusal> {
        Ok(entry_type(self, path)?.is_some_and(|kind| kind.is_dir()))
    }

    fn child_names(&self, dir: &str) -> Result<Vec<String>, Refusal> {
        self.names_of(dir, false)
            .ok_or_else(|| refused("config", format!("cannot list {dir}")))
    }
}

/// Detect whether `base_dir` holds a single unambiguous standalone project manifest and return
/// its repository-relative owned source roots (`None` when no standalone project is present).
pub(crate) fn standalone_project_roots(
    base_dir: &str,
    part_id: &str,
    directories: Option<&ContractDirectories>,
) -> Result<Option<Vec<String>>, String> {
    let Some(directories) = directories else {
        // Callers without a `ContractDirectories` handle (in-memory `TreeReader` contract tests)
        // must check for `Cargo.toml` themselves and fail closed; `core/src/part.rs` does so.
        return Ok(None);
    };
    let mut detection = Detection::default();
    let display_dir = if base_dir.is_empty() { "." } else { base_dir };
    match probe_standalone(directories.root(), &mut detection, base_dir)
        .map_err(|refusal| refusal.to_string())?
    {
        StandaloneMatch::None => Ok(None),
        StandaloneMatch::One(project) => Ok(Some(project.owned_roots)),
        StandaloneMatch::Ambiguous(languages) => Err(format!(
            "part {part_id} in {display_dir} has an ambiguous project layout ({}); declare scan in .archkeel.json or provide archkeel.toml",
            languages.join(", ")
        )),
    }
}

/// Detect deterministic single-language project evidence in `base_dir`.
/// Refuses when zero languages match or when more than one language matches (never guesses).
pub(crate) fn detect_single_language(
    root: &Root,
    detection: &mut Detection,
    base_dir: &str,
) -> Result<DeclaredScan, Refusal> {
    one_project(root, detection, base_dir)?.ok_or_else(no_project)
}

fn no_project() -> Refusal {
    refused("config", "cannot read archkeel.toml: no archkeel.toml, no contract scan, and no deterministic single-language project found")
}

fn one_project(
    root: &Root,
    detection: &mut Detection,
    base_dir: &str,
) -> Result<Option<DeclaredScan>, Refusal> {
    match probe_standalone(root, detection, base_dir)? {
        StandaloneMatch::None => Ok(None),
        StandaloneMatch::One(project) => Ok(Some(project.scan)),
        StandaloneMatch::Ambiguous(languages) => Err(refused(
            "config",
            format!(
                "ambiguous project layout ({}) in {base_dir}: declare scan in .archkeel.json or provide archkeel.toml",
                languages.join(", ")
            ),
        )),
    }
}

enum StandaloneMatch {
    None,
    One(DetectedProject),
    Ambiguous(Vec<&'static str>),
}

fn probe_standalone(
    root: &Root,
    detection: &mut Detection,
    base_dir: &str,
) -> Result<StandaloneMatch, Refusal> {
    let detectors = detectors();
    let mut errors = Vec::new();
    let mut found = probe_directory(
        root,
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
            (found.iter().any(|item| item.scan.language == name)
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
    root: &Root,
    detection: &mut Detection,
    base_dir: &str,
    detectors: &[Profile],
    mut purpose: Purpose<'_>,
) -> Result<Vec<DetectedProject>, Refusal> {
    let dir = if base_dir == "." { "" } else { base_dir };
    let mut found = Vec::new();
    for &profile in detectors {
        for name in registered(profile).manifests {
            if matches!(&purpose, Purpose::Discovery { manifests, .. } if !manifests.contains(name))
            {
                continue;
            }
            let path = join_rel(dir, name);
            if !ProjectFiles::is_file(root, &path)? {
                continue;
            }
            let result = detect(
                profile,
                root,
                detection,
                dir,
                &path,
                matches!(purpose, Purpose::Discovery { .. }),
            );
            match result {
                Ok(Some(project)) => found.push(project),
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

#[cfg(test)]
#[path = "../tests/unit/project_detect_tests.rs"]
mod tests;

/// Git supplies the candidate manifests. The shared detectors interpret them in priority order.
pub(super) fn discovery_projects(
    root: &Root,
    detection: &mut Detection,
    failures: &mut Vec<ProjectFailure>,
) -> Result<Vec<(String, String, DeclaredScan)>, Refusal> {
    let detectors = detectors();
    let paths: Vec<_> = detectors
        .iter()
        .flat_map(|&profile| registered(profile).manifests)
        .map(|name| format!("**/{name}"))
        .collect();
    let names = crate::git::project_files(root.path(), &paths)?;
    let mut dirs: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for path in names.iter().map(String::as_str) {
        let (dir, manifest) = path.rsplit_once('/').unwrap_or((".", path));
        if !dir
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
        for project in probe_directory(root, detection, dir, &detectors, purpose)? {
            projects.push((dir.to_owned(), project.manifest, project.scan));
        }
    }
    if projects.is_empty() && failures.is_empty() {
        return Err(no_project());
    }
    Ok(projects)
}
