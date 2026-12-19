// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Workspace crates, targets, and dependencies built from typed `cargo metadata` (#2914).
//!
//! This module contains no TOML parser and spawns no child process. All Cargo metadata
//! comes from `RustSettings.cargo_metadata`, supplied by `archkeel-runner`.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::cargo::{
    CargoDependencyKind, CargoEdition, CargoLockFile, CargoMetadataState, CargoPackage,
    CargoTargetKind,
};
use archkeel_source::paths::{join, normpath};
use archkeel_source::SourceTree;

#[path = "workspace_targets.rs"]
mod targets;

use crate::manifest_lines::LineIndex;
pub(crate) use crate::manifest_lines::{ident, Kind};
use crate::source::read_text;
use targets::{is_default_main, is_lib_target, secondary, target_word};

/// Workspace membership from Cargo, relative to the repository (AD-1097).
pub struct WorkspaceMembers {
    /// Scan roots with a manifest at or above the root.
    pub roots: Vec<String>,
    /// Workspace member directories without trailing slashes.
    pub dirs: BTreeSet<String>,
    /// Package names of the workspace members.
    pub names: BTreeSet<String>,
    /// Member directories whose edges can pass through an outside crate.
    pub held: BTreeSet<String>,
    /// Validated test-only features by repository-relative member directory (AD-4100).
    pub test_features: BTreeMap<String, BTreeSet<String>>,
    /// Root-relative test targets, grouped by the member that Cargo named.
    pub test_targets: BTreeMap<String, BTreeSet<String>>,
}

/// One dependency of one package: the key as written, the package it stands for and its kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Declared {
    pub key: String,
    pub package: String,
    pub kind: Kind,
}

/// Where one `path` dependency leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Destination {
    /// A directory of the source tree; the root is `""`.
    Dir(String),
    /// Two dependency entries give the same key different destinations.
    Ambiguous,
}

#[derive(Clone, Debug)]
pub(crate) struct Manifest {
    pub package: String,
    /// The library target name when it differs from the package name.
    pub lib_name: Option<String>,
    /// The name that source writes, and the package it stands for.
    pub dependencies: BTreeMap<String, String>,
    /// Each declared dependency, in Cargo order.
    pub declared: Vec<Declared>,
    /// Keys that only a registry or git entry names.
    pub remote: BTreeSet<String>,
    /// Destination of each `path` dependency by its written key (as source writes it).
    pub paths: BTreeMap<String, Destination>,
    pub features: BTreeSet<String>,
    /// Only Cargo evidence can identify which features the production scan can omit.
    pub declares_test_features: bool,
    pub edition: CargoEdition,
    pub proc_macro: bool,
}

impl Manifest {
    pub(crate) fn scoped_dependencies(&self, production: bool) -> impl Iterator<Item = &Declared> {
        self.declared
            .iter()
            .filter(move |entry| !production || entry.kind != Kind::Dev)
    }

    pub(crate) fn has_extern_prelude(&self) -> bool {
        matches!(
            self.edition,
            CargoEdition::Rust2018 | CargoEdition::Rust2021 | CargoEdition::Rust2024
        )
    }
}

/// A place that the scan cannot read: the file (or none) and the reason.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Problem {
    pub reason: String,
    pub file: String,
}

/// The file that starts one module tree of a crate.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Root {
    pub module: String,
    pub rel: String,
    /// A `tests/`, `benches/` or `examples/` target: Cargo builds it for tests only.
    pub test: bool,
    /// An executable needs its source root to disambiguate its compiler crate name.
    pub binary: bool,
}

pub(crate) struct Crate {
    pub ident: String,
    /// The directory of the manifest, relative to the source tree.
    pub dir: String,
    pub manifest: Manifest,
    /// Raw text of `Cargo.toml` for evidence excerpts and line lookup only (never parsed as TOML).
    pub text: String,
    pub lines: LineIndex,
    pub roots: Vec<Root>,
    /// The module and file that other crates reach: the library, else the main binary.
    pub primary: Option<Root>,
    /// The crate has a library target, so its primary root publishes names to other crates.
    pub library: bool,
    pub registry: crate::registry::Registry,
}

pub(crate) struct Workspace {
    pub crates: Vec<Crate>,
    pub problems: Vec<Problem>,
    /// Missing or unavailable Cargo metadata prevents complete written-site coverage (AD-2260 rule 12).
    pub unlisted_root: bool,
    /// The primary root of each crate by name; the first crate of a name wins.
    primaries: BTreeMap<String, Option<Root>>,
}

/// Build the workspace crate model from typed `CargoMetadataState`.
pub(crate) fn from_cargo(
    state: &CargoMetadataState,
    source: &mut SourceTree,
    files: &[String],
    namespace: &str,
) -> Workspace {
    let mut found = Workspace {
        crates: Vec::new(),
        problems: Vec::new(),
        unlisted_root: false,
        primaries: BTreeMap::new(),
    };
    let snapshot = match state {
        CargoMetadataState::NotProvided => {
            found.unlisted_root = true;
            found.problems.push(Problem {
                reason: "Cargo metadata was not provided: workspace membership, targets, and dependencies are unknown. Next action: invoke the Rust collector through archkeel-runner or pass RustSettings.cargo_metadata.".to_owned(),
                file: String::new(),
            });
            return found;
        }
        CargoMetadataState::Unavailable { cause, next_action } => {
            found.unlisted_root = true;
            found.problems.push(Problem {
                reason: format!("Cargo metadata unavailable: {cause}. Next action: {next_action}"),
                file: String::new(),
            });
            return found;
        }
        CargoMetadataState::Available(snapshot) => snapshot,
    };
    for problem in &snapshot.unread_configs {
        found.problems.push(Problem {
            reason: problem.reason.clone(),
            file: problem.file.clone(),
        });
    }
    let manifest_set: BTreeSet<&str> = files
        .iter()
        .filter(|f| *f == "Cargo.toml" || f.ends_with("/Cargo.toml"))
        .map(String::as_str)
        .collect();
    let locks_by_dir: BTreeMap<&str, &CargoLockFile> = snapshot
        .lock_files
        .iter()
        .map(|lock| (lock.dir.as_str(), lock))
        .collect();
    let mut seen_dirs = BTreeSet::new();
    let mut digested = BTreeSet::new();
    for ws in &snapshot.workspaces {
        let member_ids: BTreeSet<&str> = ws.workspace_members.iter().map(String::as_str).collect();
        let ws_lock = ws
            .rel_dir
            .as_deref()
            .and_then(|dir| locks_by_dir.get(dir).copied());
        for pkg in &ws.packages {
            if !member_ids.contains(pkg.id.as_str()) {
                continue;
            }
            let Some(dir) = pkg.dir.as_deref() else {
                continue;
            };
            let manifest_rel = join(dir, "Cargo.toml");
            if !manifest_set.contains(manifest_rel.as_str()) || !seen_dirs.insert(dir.to_owned()) {
                continue;
            }
            let text = read_text(source, &manifest_rel).unwrap_or_default();
            let (manifest, mut problems) = build_manifest(pkg, &manifest_rel);
            found.problems.append(&mut problems);
            let registry = crate::registry::from_cargo(pkg, ws_lock, &snapshot.overrides);
            digest_withheld(source, &registry, &mut digested);
            found.add(pkg, dir, manifest, registry, &text, files, namespace);
        }
    }
    found
        .crates
        .sort_by(|a, b| a.manifest.package.cmp(&b.manifest.package));
    found.duplicates();
    for krate in &found.crates {
        found
            .primaries
            .entry(krate.ident.clone())
            .or_insert_with(|| krate.primary.clone());
    }
    found
}

fn build_manifest(pkg: &CargoPackage, manifest_rel: &str) -> (Manifest, Vec<Problem>) {
    let mut problems = Vec::new();
    if let CargoEdition::Unknown(year) = &pkg.edition {
        problems.push(Problem {
            reason: format!("Unsupported Rust edition: {year} in {}", pkg.name),
            file: manifest_rel.to_owned(),
        });
    }
    let edition = pkg.edition.clone();
    let lib_target = pkg.targets.iter().find(|t| is_lib_target(&t.kinds));
    let lib_name = lib_target
        .filter(|t| t.name != pkg.name && t.name != ident(&pkg.name))
        .map(|t| t.name.clone());
    let proc_macro = pkg.targets.iter().any(|t| t.proc_macro);
    let mut dependencies = BTreeMap::new();
    let mut declared = Vec::new();
    let mut local = BTreeSet::new();
    let mut remote = BTreeSet::new();
    let mut paths = BTreeMap::new();
    for dep in &pkg.dependencies {
        let kind = match dep.kind {
            CargoDependencyKind::Normal => Kind::Normal,
            CargoDependencyKind::Dev => Kind::Dev,
            CargoDependencyKind::Build => Kind::Build,
        };
        let written_raw = dep.rename.as_deref().unwrap_or(&dep.name);
        let key = ident(written_raw);
        let package = ident(&dep.name);
        let destination = dep.dir.as_deref().map(|d| {
            let norm = normpath(d);
            Destination::Dir(if norm == "." { String::new() } else { norm })
        });
        if dep.path.is_some() {
            local.insert(key.clone());
        } else {
            remote.insert(key.clone());
        }
        if let Some(previous) = dependencies.insert(key.clone(), package.clone()) {
            if previous != package || paths.get(&key) != destination.as_ref() {
                local.insert(key.clone());
                paths.insert(key, Destination::Ambiguous);
            }
        } else if let Some(found) = destination {
            paths.insert(key, found);
        }
        declared.push(Declared {
            key: written_raw.to_owned(),
            package,
            kind,
        });
    }
    let mut features: BTreeSet<String> = pkg.features.iter().cloned().collect();
    features.extend(dependencies.keys().cloned());
    (
        Manifest {
            package: pkg.name.clone(),
            lib_name,
            dependencies,
            declared,
            remote: remote.difference(&local).cloned().collect(),
            paths,
            features,
            declares_test_features: pkg.declares_test_features,
            edition,
            proc_macro,
        },
        problems,
    )
}

impl Workspace {
    /// The module and file that other crates reach in the crate `package`, when it is in the
    /// workspace and has a library or a main binary.
    pub(crate) fn primary_of(&self, package: &str) -> Option<&Root> {
        self.primaries.get(package)?.as_ref()
    }

    /// Where the dependency that `krate` writes as `written` leads.
    pub(crate) fn dependency(&self, krate: &Crate, written: &str) -> Result<Option<usize>, String> {
        let Some(package) = krate.manifest.dependencies.get(written) else {
            return Ok(None);
        };
        match krate.manifest.paths.get(written) {
            None => Ok(None),
            Some(Destination::Ambiguous) => Err(format!(
                "A Cargo dependency has conflicting destinations: {written} in {}",
                join(&krate.dir, "Cargo.toml")
            )),
            Some(Destination::Dir(dir)) => Ok(self
                .crates
                .iter()
                .position(|member| &member.dir == dir && &member.ident == package)),
        }
    }

    /// The module and file of the scanned member that `written` reaches, when it reaches one.
    pub(crate) fn member_of(&self, krate: &Crate, written: &str) -> Result<Option<&Root>, String> {
        Ok(self
            .dependency(krate, written)?
            .and_then(|index| self.crates[index].primary.as_ref()))
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "internal assembly helper matching previous add() shape"
    )]
    fn add(
        &mut self,
        pkg: &CargoPackage,
        dir: &str,
        manifest: Manifest,
        registry: crate::registry::Registry,
        text: &str,
        files: &[String],
        namespace: &str,
    ) {
        if let Some(name) = &manifest.lib_name {
            self.problems.push(Problem {
                reason: format!(
                    "The library name {name} differs from the package name {}: a path to it is not read",
                    manifest.package
                ),
                file: join(dir, "Cargo.toml"),
            });
        }
        let package = ident(&manifest.package);
        let mut targets = Vec::new();
        let mut seen = BTreeSet::new();
        for target in &pkg.targets {
            let Some(rel) = target.rel_path.as_deref() else {
                continue;
            };
            if !files.iter().any(|f| f == rel) {
                self.unlisted_root = true;
                self.problems.push(Problem {
                    reason: format!(
                        "The manifest names a source file that the scan did not list: {rel}"
                    ),
                    file: join(dir, "Cargo.toml"),
                });
                continue;
            }
            if seen.insert(rel.to_owned()) {
                targets.push((target, rel.to_owned()));
            }
        }
        targets.sort_by_key(|(_, rel)| (!within(dir, rel), rel.clone()));
        let has_lib = targets.iter().any(|(t, _)| is_lib_target(&t.kinds));
        let main_bin = (!has_lib).then(|| {
            let bin = |(t, _): &&(&archkeel_facts::cargo::CargoTarget, String)| {
                t.kinds.contains(&CargoTargetKind::Bin)
            };
            targets
                .iter()
                .filter(bin)
                .position(|(t, _)| t.name == manifest.package)
                .or_else(|| {
                    targets
                        .iter()
                        .filter(bin)
                        .position(|(_, rel)| is_default_main(dir, rel))
                })
        });
        let mut roots = Vec::new();
        let mut primary = None;
        let mut bins = 0;
        for (target, rel) in targets {
            let (word, test, binary) = target_word(&target.kinds);
            let is_bin = word == "bin";
            let is_lib = word == "lib";
            let main = is_lib || (is_bin && main_bin == Some(Some(bins)));
            bins += usize::from(is_bin);
            let name = if main {
                package.clone()
            } else {
                secondary(&package, word, &target.name)
            };
            let root = Root {
                module: format!("{namespace}.{name}"),
                rel,
                test,
                binary,
            };
            if main {
                primary = Some(root.clone());
            }
            roots.push(root);
        }
        self.crates.push(Crate {
            ident: package,
            dir: dir.to_owned(),
            manifest,
            text: text.to_owned(),
            lines: LineIndex::new(text),
            roots,
            primary,
            library: has_lib,
            registry,
        });
    }

    fn duplicates(&mut self) {
        for pair in self.crates.windows(2) {
            if pair[0].ident == pair[1].ident {
                self.problems.push(Problem {
                    reason: format!("Two crates have the name {}", pair[0].ident),
                    file: String::new(),
                });
            }
        }
    }
}

fn within(dir: &str, rel: &str) -> bool {
    archkeel_source::paths::within(if dir.is_empty() { "." } else { dir }, rel)
}

impl Crate {
    /// Whether a root file is in the directory of this crate.
    pub(crate) fn holds(&self, root: &Root) -> bool {
        self.contains(&root.rel)
    }

    /// Whether a file is in the directory of this crate.
    pub(crate) fn contains(&self, rel: &str) -> bool {
        within(&self.dir, rel)
    }
}

/// Digest cited override files so Admission accepts Evidence records referencing them.
fn digest_withheld(
    source: &mut SourceTree,
    registry: &crate::registry::Registry,
    digested: &mut BTreeSet<String>,
) {
    for cited in registry.withheld.values() {
        if cited.line > 0 && digested.insert(cited.rel.clone()) && source.is_file(&cited.rel) {
            let _ = read_text(source, &cited.rel);
        }
    }
}

/// Package names and workspace root directories indexed by repo-relative dir from `cargo metadata`.
pub(crate) fn cargo_index(cargo: &CargoMetadataState) -> (BTreeMap<&str, String>, BTreeSet<&str>) {
    let mut names = BTreeMap::new();
    let mut dirs = BTreeSet::new();
    let CargoMetadataState::Available(snapshot) = cargo else {
        return (names, dirs);
    };
    for ws in &snapshot.workspaces {
        if let Some(dir) = ws.rel_dir.as_deref() {
            dirs.insert(dir);
        }
        for pkg in &ws.packages {
            if let Some(dir) = pkg.dir.as_deref() {
                names.entry(dir).or_insert_with(|| pkg.name.clone());
            }
            record_dep_dirs(pkg, &mut names);
        }
    }
    (names, dirs)
}

fn record_dep_dirs<'a>(pkg: &'a CargoPackage, names: &mut BTreeMap<&'a str, String>) {
    for dep in &pkg.dependencies {
        if let Some(dir) = dep.dir.as_deref() {
            names.entry(dir).or_insert_with(|| dep.name.clone());
        }
    }
}
