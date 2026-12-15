// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Resolve project identities and reconcile measured file ownership for Discovery only.

use super::{
    built, config_resolve, finish_prepared, project_detect, refused, repository, test_features,
    Duration, Identity, LanguagePrepared, PhaseClock, PrepareError, Refusal, Scanned, TomlSource,
};
use std::collections::{BTreeMap, BTreeSet};

struct Project {
    id: String,
    manifest: String,
    prepared: LanguagePrepared,
}

/// Independent projects bound to the same verified repository snapshot.
pub struct DiscoveryPlan {
    projects: Vec<Project>,
    failures: Vec<ProjectFailure>,
}

/// One project whose producer could not supply observations.
pub struct ProjectFailure {
    /// Stable scope label in the inventory.
    pub id: String,
    /// Repository-relative source of the project settings.
    pub manifest: String,
    /// Original producer diagnostic.
    pub reason: String,
}

/// Validated observations and their explicitly incomplete siblings.
pub struct DiscoveryResult {
    /// Validated files and observations by project.
    pub scans: Vec<(String, Scanned)>,
    /// Projects that could not be collected.
    pub failures: Vec<ProjectFailure>,
    /// Publish project names for multi-project and nested scans.
    pub scoped: bool,
}

impl LanguagePrepared {
    /// Prepare a Discovery scan without requiring `archkeel.toml` when `config_optional` is true.
    pub fn prepare_discovery(
        identity: &Identity<'_>,
        config_optional: bool,
        code_index: bool,
        clock: Option<&PhaseClock>,
    ) -> Result<DiscoveryPlan, PrepareError> {
        let started = clock.map(PhaseClock::now);
        built(test_features())?;
        let root = repository::root_of(identity)?;
        let source = if config_optional {
            TomlSource::Optional(identity.config)
        } else {
            TomlSource::Explicit(identity.config)
        };
        let automatic = match source {
            TomlSource::Optional(path) => {
                repository::safe_config(path)?;
                root.absent(path)
            }
            _ => false,
        };
        let mut failures = Vec::new();
        let configs = if automatic {
            project_detect::discovery_projects(&root, &mut failures)?
                .into_iter()
                .map(|(dir, manifest, scan)| {
                    let config =
                        config_resolve::resolve_without_toml(&root, &dir, Some(&scan), false)?;
                    Ok::<_, PrepareError>((dir, manifest, config))
                })
                .collect::<Result<Vec<_>, _>>()?
        } else {
            vec![(
                ".".to_owned(),
                identity.config.to_owned(),
                config_resolve::resolve(&root, "", source, None, false, None)?,
            )]
        };
        let snapshot = repository::verify_snapshot(&root, identity)?;
        let mut projects = Vec::with_capacity(configs.len());
        let mut elapsed = PhaseClock::elapsed(clock, started);
        let mut dirs = BTreeSet::new();
        let shared: BTreeSet<_> = configs
            .iter()
            .filter_map(|(dir, _, _)| (!dirs.insert(dir.clone())).then_some(dir.clone()))
            .collect();
        for (dir, manifest, config) in configs {
            let mut prepared =
                finish_prepared(root.clone(), snapshot.clone(), config, None, elapsed);
            elapsed = Duration::ZERO;
            let language = prepared.language;
            let id = if shared.contains(&dir) {
                format!("{}:{}", dir, language.as_str())
            } else {
                dir.clone()
            };
            if automatic {
                prepared.producer.manifest = Some(manifest.clone());
            }
            if code_index {
                prepared.include_project_tests(&dir, &dirs)?;
            }
            projects.push(Project {
                id,
                manifest,
                prepared,
            });
        }
        Ok(DiscoveryPlan { projects, failures })
    }
}

impl DiscoveryPlan {
    /// A workspace can already own a nested manifest. Reject duplicate source claims.
    pub fn collect(
        self,
        clock: Option<&PhaseClock>,
        explorer: bool,
    ) -> Result<DiscoveryResult, Refusal> {
        let mut owners = BTreeMap::new();
        let mut scans = Vec::new();
        let mut failures = self.failures;
        for Project {
            id,
            manifest,
            prepared,
        } in self.projects
        {
            if owners.contains_key(&manifest) {
                continue;
            }
            let scanned = match prepared.collect(clock, explorer) {
                Ok(scan) => scan,
                Err(error) if error.kind == super::RefusalKind::Project => {
                    failures.push(ProjectFailure {
                        id,
                        manifest,
                        reason: error.reason,
                    });
                    continue;
                }
                Err(error) => return Err(error),
            };
            // Selection also contains sources the collector could not map. Only a
            // published file establishes ownership for the Explorer inventory.
            let observed = &scanned.reply.facts().files;
            if let Some((path, first)) = observed.iter().find_map(|file| {
                let path = &file.rel_path;
                owners.get(path).map(|first| (path, first))
            }) {
                failures.push(ProjectFailure {
                    reason: format!("overlapping projects {first} and {id} select {path}"),
                    id,
                    manifest,
                });
                continue;
            }
            owners.extend(
                observed
                    .iter()
                    .map(|file| (file.rel_path.clone(), id.clone())),
            );
            scans.push((id, scanned));
        }
        if scans.is_empty() {
            return Err(refused(
                "collector",
                failures
                    .iter()
                    .map(|f| format!("{}: {}", f.manifest, f.reason))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ));
        }
        let scoped = !failures.is_empty() || scans.len() > 1 || scans[0].0 != ".";
        Ok(DiscoveryResult {
            scans,
            failures,
            scoped,
        })
    }
}
