// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Resolve project identities and reconcile measured file ownership for Discovery only.

use super::{
    built, config_resolve, finish_prepared, project_detect, refused, repository, test_features,
    Duration, Identity, LanguagePrepared, PhaseClock, PrepareError, Refusal, Scanned, TomlSource,
};
use crate::git::GitListing;
use crate::producers::project_files::ProjectTree;
use crate::refusal::ProjectFailure;
use std::collections::{BTreeMap, BTreeSet};

type Collected = Option<Result<Scanned, Refusal>>;

struct Project {
    id: String,
    manifest: String,
    language: archkeel_facts::language::Language,
    /// Empty after its collector ran.
    prepared: Option<LanguagePrepared>,
}

/// Independent projects bound to the same verified repository source input.
pub struct DiscoveryPlan {
    projects: Vec<Project>,
    failures: Vec<ProjectFailure>,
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

struct DiscoveryConfigs {
    root: repository::Root,
    automatic: bool,
    configs: Vec<(String, String, crate::config::Config)>,
    failures: Vec<ProjectFailure>,
    dirs: BTreeSet<String>,
    shared: BTreeSet<String>,
}

fn resolve_discovery_configs(
    identity: &Identity<'_>,
    config_optional: bool,
    listing: &GitListing,
) -> Result<DiscoveryConfigs, PrepareError> {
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
    let mut detection = crate::producers::Detection::default();
    let mut failures = Vec::new();
    let configs = if automatic {
        let mut files = ProjectTree::new(&root, listing)?;
        project_detect::discovery_projects(&mut files, &mut detection, &mut failures)?
            .into_iter()
            .map(|(dir, manifest, scan)| {
                let config =
                    config_resolve::resolve_without_toml(&root, listing, &dir, Some(&scan), false)?;
                Ok::<_, PrepareError>((dir, manifest, config))
            })
            .collect::<Result<Vec<_>, _>>()?
    } else {
        vec![(
            ".".to_owned(),
            identity.config.to_owned(),
            config_resolve::resolve(&root, listing, "", source, None, false, None)?,
        )]
    };
    let mut dirs = BTreeSet::new();
    let shared: BTreeSet<_> = configs
        .iter()
        .filter_map(|(dir, _, _)| (!dirs.insert(dir.clone())).then_some(dir.clone()))
        .collect();
    Ok(DiscoveryConfigs {
        root,
        automatic,
        configs,
        failures,
        dirs,
        shared,
    })
}

impl LanguagePrepared {
    /// Prepare a Discovery scan without requiring `archkeel.toml` when `config_optional` is true.
    pub fn prepare_discovery(
        identity: &Identity<'_>,
        directories: &crate::ContractDirectories,
        config_optional: bool,
        code_index: Option<crate::CodeIndex>,
        clock: Option<&PhaseClock>,
    ) -> Result<DiscoveryPlan, PrepareError> {
        let started = clock.map(PhaseClock::now);
        let listing = directories.listing()?;
        let DiscoveryConfigs {
            root,
            automatic,
            configs,
            failures,
            dirs,
            shared,
        } = resolve_discovery_configs(identity, config_optional, listing)?;
        let source_input = repository::verify_source_input(&root, identity)?;
        let mut projects = Vec::with_capacity(configs.len());
        let mut elapsed = PhaseClock::elapsed(clock, started);
        for (dir, manifest, config) in configs {
            let mut prepared = finish_prepared(
                root.clone(),
                source_input.clone(),
                listing.clone(),
                config,
                None,
                elapsed,
            );
            elapsed = Duration::ZERO;
            let language = prepared.language;
            let id = if shared.contains(&dir) {
                format!("{}:{}", dir, language.as_str())
            } else {
                dir.clone()
            };
            prepared.producer.verification = false;
            if automatic {
                prepared.producer.manifest = Some(manifest.clone());
            }
            if let Some(index) = code_index {
                prepared.include_project_tests(&dir, &dirs, index)?;
            }
            projects.push(Project {
                id,
                manifest,
                language,
                prepared: Some(prepared),
            });
        }
        Ok(DiscoveryPlan { projects, failures })
    }

    /// Resolve Discovery project policies from an already-verified [`crate::source_inventory::SourceInventory`]
    /// without repeating `survey`, `git::head`, or `git::dirty`.
    pub fn prepare_discovery_policies(
        identity: &Identity<'_>,
        config_optional: bool,
        inventory: &crate::source_inventory::SourceInventory,
    ) -> Result<Vec<(String, crate::producers::settings::PartPolicy)>, PrepareError> {
        let DiscoveryConfigs {
            root,
            configs,
            shared,
            ..
        } = resolve_discovery_configs(identity, config_optional, &inventory.listing)?;
        let source_input = archkeel_facts::request::SourceInput {
            root: inventory.canonical_root.clone(),
            git_head: inventory.git_head.clone(),
            dirty: archkeel_facts::envelope::Dirty::Known(inventory.dirty),
        };
        let mut out = Vec::with_capacity(configs.len());
        for (dir, _manifest, config) in configs {
            let prepared = finish_prepared(
                root.clone(),
                source_input.clone(),
                inventory.listing.clone(),
                config,
                None,
                Duration::ZERO,
            );
            let id = if shared.contains(&dir) {
                format!("{dir}:{}", prepared.language.as_str())
            } else {
                dir
            };
            out.push((id, prepared.policy()));
        }
        Ok(out)
    }
}

impl DiscoveryPlan {
    /// Collect Code for each project without compiler builds.
    pub fn collect_code(mut self, clock: Option<&PhaseClock>) -> Result<DiscoveryResult, Refusal> {
        for prepared in self.projects.iter_mut().filter_map(|p| p.prepared.as_mut()) {
            prepared.disable_rustc_facts();
        }
        self.collect(clock, true)
    }

    /// A workspace can already own a nested manifest. Reject duplicate source claims.
    pub fn collect(
        self,
        clock: Option<&PhaseClock>,
        explorer: bool,
    ) -> Result<DiscoveryResult, Refusal> {
        let mut owners = BTreeMap::new();
        let mut scans = Vec::new();
        let mut failures = self.failures;
        let mut projects = self.projects;
        let mut collected: Vec<Collected> = projects.iter().map(|_| None).collect();
        for index in 0..projects.len() {
            if owners.contains_key(&projects[index].manifest) {
                continue;
            }
            if collected[index].is_none() {
                collect_batch(
                    &mut projects,
                    &mut collected,
                    index,
                    &owners,
                    clock,
                    explorer,
                )?;
            }
            let Some(result) = collected[index].take() else {
                return Err(refused("collector", "a project has no collection result"));
            };
            let id = std::mem::take(&mut projects[index].id);
            let manifest = std::mem::take(&mut projects[index].manifest);
            let scanned = match result {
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

/// Collect the project at `first` together with the next open project of each other language.
/// One language runs one collector at a time: the memory limit of a Rust navigation worker is per
/// process, and an earlier project of the same language can own a later manifest.
/// The caller applies ownership in the original order.
fn collect_batch(
    projects: &mut [Project],
    collected: &mut [Collected],
    first: usize,
    owners: &BTreeMap<String, String>,
    clock: Option<&PhaseClock>,
    explorer: bool,
) -> Result<(), Refusal> {
    let mut batch = Vec::new();
    let mut languages = Vec::new();
    for (index, project) in projects.iter_mut().enumerate().skip(first) {
        if owners.contains_key(&project.manifest) || languages.contains(&project.language) {
            continue;
        }
        // A collected project that is not yet applied also holds its language.
        languages.push(project.language);
        if let Some(prepared) = project.prepared.take() {
            batch.push((index, prepared));
        }
    }
    let timed = clock.is_some();
    let mut batch = batch.into_iter();
    let Some((index, prepared)) = batch.next() else {
        return Ok(());
    };
    std::thread::scope(|scope| {
        let mut others = Vec::new();
        for (other, prepared) in batch {
            let handle = std::thread::Builder::new()
                .spawn_scoped(scope, move || {
                    let local = timed.then(PhaseClock::monotonic);
                    prepared.collect(local.as_ref(), explorer)
                })
                .map_err(|why| refused("collector", format!("cannot start collector: {why}")))?;
            others.push((other, handle));
        }
        collected[index] = Some(prepared.collect(clock, explorer));
        for (other, handle) in others {
            collected[other] = Some(
                handle
                    .join()
                    .map_err(|_| refused("collector", "the collector stopped with a panic"))?,
            );
        }
        Ok(())
    })
}

#[cfg(test)]
#[path = "../tests/unit/discovery_tests.rs"]
mod tests;
