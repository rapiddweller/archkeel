// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The workspace members and the configurations of the matrix (AD-1047).

use crate::outside_reach::dependents;
use crate::rustc_facts_command::{resolve_metadata, WorkspaceMetadata};
use archkeel_facts::type_reach::{matrix, Config, Unavailable, MAX_FEATURES};
use archkeel_rust_collector::WorkspaceMembers;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "rustc_facts_features.rs"]
mod features;

/// The workspace members that `cargo metadata` names: only these crates are workspace code. A path
/// dependency is no member, wherever its directory is.
#[derive(Default)]
pub(crate) struct Members {
    /// The `Cargo.toml` path of each member.
    pub(crate) manifests: BTreeSet<String>,
    /// For each member, its canonical manifest directory and the canonical root source files of its targets.
    /// A member run of the driver must match one pair: the directory and a root file of the same member.
    pub(crate) roots: BTreeMap<String, BTreeMap<String, TargetRole>>,
    /// The directory of each member, relative to the scan root, with a closing slash.
    pub(crate) dirs: Vec<String>,
    /// The features of the members, `default` excluded: each one alone is a configuration.
    features: Vec<(String, String)>,
    test_features: features::TestFeatures,
    /// The package name of each member.
    pub(crate) names: BTreeSet<String>,
}

impl Members {
    pub(crate) fn requires_feature_proof(&self) -> bool {
        !self.test_features.is_empty()
    }

    /// `None` rejects incomplete evidence. `Some(false)` skips a non-member or a progress message.
    pub(crate) fn workspace_artifact(&self, row: &Value) -> Option<bool> {
        let reason = row.get("reason")?.as_str()?;
        if !matches!(reason, "compiler-artifact" | "build-script-executed") {
            return Some(false);
        }
        let scope = if self.test_features.is_empty() {
            None
        } else {
            self.test_features.get(row.get("package_id")?.as_str()?)
        };
        if reason == "build-script-executed" {
            // A script can inject a feature without changing Cargo's feature list.
            if scope.is_some() {
                features::script_preserves_features(row)?;
            }
            return Some(false);
        }
        let manifest = row.get("manifest_path")?.as_str()?;
        if scope.is_some_and(|(path, tests)| {
            manifest != path || !features::disjoint(&row["features"], tests)
        }) {
            return None;
        }
        Some(self.manifests.contains(manifest))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TargetRole {
    Binary,
    BuildScript,
    Test,
    Other,
    Ambiguous,
}

impl TargetRole {
    fn observe(&mut self, role: Self) {
        if *self != role {
            *self = Self::Ambiguous;
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Binary => "bin",
            Self::BuildScript => "build_script",
            Self::Test => "test",
            Self::Other => "other",
            Self::Ambiguous => "ambiguous",
        }
    }
}

/// The members of a workspace, from the JSON that `cargo metadata --no-deps` printed.
pub(crate) fn members(
    metadata: &[u8],
    scan_root: &Path,
    production: bool,
) -> Result<Members, Unavailable> {
    let meta: Value = serde_json::from_slice(metadata).map_err(|_| Unavailable::MetadataFailed)?;
    members_from_value(&meta, scan_root, production)
}

fn member_ids(meta: &Value) -> BTreeSet<&str> {
    meta.get("workspace_members")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn members_from_value(
    meta: &Value,
    scan_root: &Path,
    production: bool,
) -> Result<Members, Unavailable> {
    let ids = member_ids(meta);
    let mut found = Members::default();
    let text =
        |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
    for package in meta
        .get("packages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let (Some(id), Some(name), Some(path)) = (
            text(package, "id"),
            text(package, "name"),
            text(package, "manifest_path"),
        ) else {
            continue;
        };
        if !ids.contains(id.as_str()) {
            continue;
        }
        let dir = Path::new(&path).parent().unwrap_or(Path::new(&path));
        let real_dir = std::fs::canonicalize(dir)
            .map_err(|_| Unavailable::MetadataFailed)?
            .to_string_lossy()
            .replace('\\', "/");
        if let Ok(relative) = dir.strip_prefix(scan_root) {
            found.dirs.push(
                format!("{}/", relative.display())
                    .trim_start_matches('/')
                    .to_string(),
            );
        }
        // A member that is a link has two paths: the facts name the real files (the scan lists those), so
        // the real directory is a member directory too. Without it the facts of the member read as foreign.
        // The root member (its real directory is the scan root) has the directory "" already.
        if let Some(relative) = Path::new(&real_dir)
            .strip_prefix(scan_root)
            .ok()
            .filter(|relative| !relative.as_os_str().is_empty())
        {
            let real = format!("{}/", relative.display());
            if !found.dirs.contains(&real) {
                found.dirs.push(real);
            }
        }
        found.names.insert(name.clone());
        found.manifests.insert(path.clone());

        for target in package
            .get("targets")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(src) = text(target, "src_path").and_then(|p| std::fs::canonicalize(p).ok())
            else {
                continue;
            };
            let role = match target["kind"].as_array().map(Vec::as_slice) {
                Some([kind]) if kind == "bin" => TargetRole::Binary,
                Some([kind]) if kind == "custom-build" => TargetRole::BuildScript,
                Some([kind]) if kind == "test" || kind == "bench" || kind == "example" => {
                    TargetRole::Test
                }
                _ => TargetRole::Other,
            };
            found
                .roots
                .entry(real_dir.clone())
                .or_default()
                .entry(src.to_string_lossy().replace('\\', "/"))
                .and_modify(|known| known.observe(role))
                .or_insert(role);
        }
        let tests = if production {
            features::declared(package)?
        } else {
            BTreeSet::new()
        };
        let features = package.get("features").and_then(Value::as_object);
        for feature in features
            .into_iter()
            .flat_map(|f| f.keys())
            .filter(|f| *f != "default" && !tests.contains(*f))
        {
            found.features.push((name.clone(), feature.clone()));
        }
        if !tests.is_empty() {
            found.test_features.insert(id, (path, tests));
        }
    }
    if found.manifests.is_empty() {
        return Err(Unavailable::MetadataFailed);
    }
    if !found.test_features.is_empty() {
        features::check_dependencies(meta, &found.test_features)?;
    }
    found.features.sort();
    Ok(found)
}

/// The matrix: the three fixed configurations and each feature of a member alone. More features than the
/// cap give no facts; no configuration is dropped silently.
pub(crate) fn configs(members: &Members) -> Result<Vec<Config>, Unavailable> {
    if members.features.len() > MAX_FEATURES {
        return Err(Unavailable::TooManyFeatures(members.features.len()));
    }
    let alone = members
        .features
        .iter()
        .map(|(package, feature)| Config::Feature {
            package: package.clone(),
            feature: feature.clone(),
        });
    Ok(matrix().into_iter().chain(alone).collect())
}

/// The Cargo flags of one configuration.
pub(crate) fn flags(config: &Config, members: &Members) -> Vec<String> {
    match config {
        Config::Default => Vec::new(),
        Config::NoDefaultFeatures => vec!["--no-default-features".to_string()],
        Config::AllFeatures if !members.test_features.is_empty() => members
            .features
            .iter()
            .flat_map(|(package, name)| ["--features".to_owned(), format!("{package}/{name}")])
            .collect(),
        Config::AllFeatures => vec!["--all-features".to_string()],
        Config::Feature { package, feature } => vec![
            "--no-default-features".to_string(),
            "--features".to_string(),
            format!("{package}/{feature}"),
        ],
    }
}

/// Give `cmd` the variables of the driver. A `[env]` table with `force = true` in a config file of the
/// repository would beat a plain variable, so each one also goes through `--config`, which beats every
/// config file. The member list and the registry directory are made in `base`; an existing registry stays. `None` when that fails.
pub(crate) fn set_driver_vars(
    cmd: &mut Command,
    base: &Path,
    members: &Members,
    vars: &[(&str, String)],
) -> Option<()> {
    let list = base.join("members.tsv");
    let pairs: Vec<String> = (members.roots.iter())
        .flat_map(|(dir, roots)| {
            roots
                .iter()
                .map(move |(root, role)| format!("{dir}\t{root}\t{}", role.word()))
        })
        .collect();
    if pairs
        .iter()
        .any(|pair| pair.matches('\t').count() != 2 || pair.contains('\n'))
    {
        return None;
    }
    std::fs::write(&list, pairs.join("\n")).ok()?;
    // The registry persists with the work directory: Cargo keeps an unchanged member fresh, the driver does not
    // run for it, and a dependent must still find its crate id. A change of members resets the directory.
    let registry = base.join("registry");
    std::fs::create_dir_all(&registry).ok()?;
    let own = [
        ("AK_FACTS_MEMBERS", list.display().to_string()),
        ("AK_FACTS_REGISTRY", registry.display().to_string()),
    ];
    for (name, value) in vars
        .iter()
        .map(|(n, v)| (*n, v))
        .chain(own.iter().map(|(n, v)| (*n, v)))
    {
        let text = serde_json::to_string(value).ok()?;
        cmd.env(name, value).args([
            "--config".to_string(),
            format!("env.{name}.value={text}"),
            "--config".to_string(),
            format!("env.{name}.force=true"),
        ]);
    }
    Some(())
}

/// The members of the workspace of each scan root that has a `Cargo.toml` at or above it. `roots` lists those scan roots and
/// `members` the directory of each member, relative to the repository root, without a closing slash.
/// A single compiler build matrix can cover only one workspace.
pub(crate) fn for_scan(
    repository: &Path,
    scan_roots: &[String],
    build: bool,
    production: bool,
    metadata: &mut WorkspaceMetadata<'_>,
) -> Result<(WorkspaceMembers, bool), String> {
    let real = repository
        .canonicalize()
        .map_err(|why| format!("cannot read the repository root: {why}"))?;
    let (mut roots, mut found, mut names) = (Vec::new(), BTreeSet::new(), BTreeSet::new());
    let mut held = BTreeSet::new();
    let mut test_targets: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut test_features = BTreeMap::new();
    let mut workspaces = BTreeSet::new();
    let mut by_manifest: BTreeMap<PathBuf, (Members, BTreeSet<String>)> = BTreeMap::new();
    // A member below no scan root is not read: the scan treats it as code outside.
    let scanned: Vec<String> = (scan_roots.iter())
        .filter_map(|r| real.join(r).canonicalize().ok())
        .map(|r| r.to_string_lossy().replace('\\', "/"))
        .collect();
    for root in scan_roots {
        let Some(manifest) = nearest_manifest(&real, root) else {
            continue;
        };
        let manifest = manifest
            .canonicalize()
            .map_err(|why| format!("cannot read {}: {why}", manifest.display()))?;
        let (all, outside) = match by_manifest.entry(manifest.clone()) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(slot) => {
                // Parse `cargo metadata` once per unique manifest and share across `members` and `outside_of`.
                let answer = metadata.read(&manifest)?;
                let meta: Value = serde_json::from_slice(answer).map_err(|_| {
                    format!(
                        "cargo metadata of {} names no workspace member",
                        manifest.display()
                    )
                })?;
                let all = members_from_value(&meta, &real, production).map_err(|_| {
                    format!(
                        "cargo metadata of {} does not establish workspace membership and feature scope",
                        manifest.display()
                    )
                })?;
                let outside = outside_of(&meta, &all, &scanned, build, production);
                slot.insert((all, outside))
            }
        };
        let root = root.trim_end_matches('/');
        roots.push(root.to_owned());
        names.extend(all.names.iter().cloned());
        for (path, tests) in all.test_features.values() {
            let dir = Path::new(path)
                .parent()
                .ok_or("missing package directory")?
                .canonicalize()
                .map_err(|why| why.to_string())?;
            if let Ok(relative) = dir.strip_prefix(&real) {
                test_features.insert(relative.to_string_lossy().replace('\\', "/"), tests.clone());
            }
        }
        // The walk lists a file under the path of its scan root. A scan root that is a symlink has another real path
        // than the member directory has, so each member below the real root is also listed under the root path.
        found.extend(listed_under_root(&real, root, all.roots.keys()));
        held.extend(listed_under_root(&real, root, outside.iter()));
        held.extend(outside.iter().filter_map(|dir| {
            let relative = Path::new(dir).strip_prefix(&real).ok()?;
            Some(relative.to_string_lossy().replace('\\', "/"))
        }));
        // The source tree lists paths with `/`; the members reader prints the separator of the platform.
        // A member that is a symlink has two paths: Cargo builds the one it names, and the walk lists the real one.
        for (real_dir, targets) in &all.roots {
            if let Ok(relative) = Path::new(real_dir).strip_prefix(&real) {
                let member = relative.to_string_lossy().replace('\\', "/");
                found.insert(member.clone());
                let tests = test_targets.entry(member).or_default();
                tests.extend(
                    targets
                        .iter()
                        .filter(|(_, role)| **role == TargetRole::Test)
                        .filter_map(|(file, _)| Path::new(file).strip_prefix(&real).ok())
                        .map(|file| file.to_string_lossy().replace('\\', "/")),
                );
            }
        }
        found.extend(
            all.dirs
                .iter()
                .map(|d| d.replace('\\', "/").trim_end_matches('/').to_owned()),
        );
        workspaces.insert(all.manifests.clone());
    }
    let single_workspace = workspaces.len() == 1 && roots.len() == scan_roots.len();
    Ok((
        WorkspaceMembers {
            roots,
            dirs: found,
            names,
            held,
            test_targets,
            test_features,
        },
        single_workspace,
    ))
}

/// The `Cargo.toml` in the scan root, else in the nearest directory above it, up to the repository root. A
/// workspace often sits above the scan root, and `cargo metadata` of any of its members lists them all.
fn nearest_manifest(repository: &Path, root: &str) -> Option<PathBuf> {
    let mut dir = repository.join(root);
    loop {
        let manifest = dir.join("Cargo.toml");
        if manifest.is_file() {
            return Some(manifest);
        }
        if dir == repository || !dir.pop() {
            return None;
        }
    }
}

/// The member directories below the real path of a scan root, under the path of the root.
fn listed_under_root<'a>(
    real: &Path,
    root: &str,
    dirs: impl Iterator<Item = &'a String>,
) -> Vec<String> {
    let Ok(real_root) = real.join(root).canonicalize() else {
        return Vec::new();
    };
    let below = |dir: &String| {
        let relative = Path::new(dir).strip_prefix(&real_root).ok()?;
        let relative = relative.to_string_lossy().replace('\\', "/");
        Some(
            format!("{root}/{relative}")
                .trim_end_matches('/')
                .to_owned(),
        )
    };
    dirs.filter_map(below).collect()
}

/// The members whose edges pass through code that the scan does not read (`outside_reach`).
fn outside_of(
    meta: &Value,
    all: &Members,
    scanned: &[String],
    build: bool,
    production: bool,
) -> BTreeSet<String> {
    let ids = member_ids(meta);
    let below = |dir: &String| {
        scanned
            .iter()
            .any(|r| dir == r || dir.starts_with(&format!("{r}/")))
    };
    let dirs: BTreeMap<String, BTreeSet<String>> = (all.roots.iter())
        .filter(|(dir, _)| below(dir))
        .map(|(dir, files)| (dir.clone(), files.keys().cloned().collect()))
        .collect();
    let resolved = meta
        .get("workspace_root")
        .and_then(Value::as_str)
        .map(Path::new)
        .and_then(|root| resolve_metadata(root).map(|full| (root, full)));
    dependents(meta, &ids, &dirs, &all.names, resolved, build, production)
}
