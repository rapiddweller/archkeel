// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The crates below the scan roots and the file that starts each module tree.
//!
//! The collector reads each `Cargo.toml` itself. It never starts `cargo`: a collector has no
//! child process and no network (AD-316). `cargo metadata` is the oracle of the tests instead.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::manifest::{self, ident, Manifest, Target, TargetKind};
use crate::manifest_lines::LineIndex;
use crate::paths::normalize;
use crate::source::read_text;
use crate::toml::{self, Table};
use archkeel_source::paths::{dirname, join};
use archkeel_source::SourceTree;

#[path = "redirects.rs"]
mod redirects;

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

/// One manifest, read once: its table and its text.
pub(crate) struct Parsed {
    pub(crate) table: Table,
    text: String,
    pub(crate) dir: String,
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
    /// The text of `Cargo.toml`, read once, and the line of each dependency in it.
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
    /// An unlisted manifest root prevents complete written-site coverage (AD-2260 rule 12).
    pub unlisted_root: bool,
    /// The primary root of each crate by name; the first crate of a name wins.
    primaries: BTreeMap<String, Option<Root>>,
}

/// Find the crates among `files`, all the files below the scan roots.
pub(crate) fn discover(source: &mut SourceTree, files: &[String], namespace: &str) -> Workspace {
    let mut found = Workspace {
        crates: Vec::new(),
        problems: Vec::new(),
        unlisted_root: false,
        primaries: BTreeMap::new(),
    };
    let manifests: Vec<String> = files.iter().filter(|f| is_manifest(f)).cloned().collect();
    for (file, reason) in redirects::unread(source, &manifests) {
        found.problems.push(Problem { reason, file });
    }
    let mut tables: BTreeMap<String, Option<Rc<Parsed>>> = BTreeMap::new();
    for file in files.iter().filter(|file| is_manifest(file)) {
        let dir = dirname(file).to_owned();
        match manifest_table(source, &mut tables, &dir) {
            Err(reason) => found.problems.push(Problem {
                reason,
                file: file.clone(),
            }),
            Ok(None) => {}
            Ok(Some(parsed)) => {
                found.member(source, &mut tables, (&dir, &parsed), files, namespace);
            }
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

fn is_manifest(file: &str) -> bool {
    file == "Cargo.toml" || file.ends_with("/Cargo.toml")
}

/// The manifest of `dir`, read and parsed once; `Ok(None)` when the directory has none.
fn manifest_table(
    source: &mut SourceTree,
    tables: &mut BTreeMap<String, Option<Rc<Parsed>>>,
    dir: &str,
) -> Result<Option<Rc<Parsed>>, String> {
    if let Some(known) = tables.get(dir) {
        return Ok(known.clone());
    }
    let rel = join(dir, "Cargo.toml");
    let table = if source.is_file(&rel) {
        let text = read_text(source, &rel)?;
        let table = toml::parse(&text).map_err(|error| format!("Cannot read {rel}: {error}"))?;
        Some(Rc::new(Parsed {
            table,
            text,
            dir: dir.to_owned(),
        }))
    } else {
        None
    };
    tables.insert(dir.to_owned(), table.clone());
    Ok(table)
}

/// The nearest workspace manifest at or above `dir`.
fn workspace_manifest(
    source: &mut SourceTree,
    tables: &mut BTreeMap<String, Option<Rc<Parsed>>>,
    dir: &str,
) -> Option<Rc<Parsed>> {
    let mut at = dir.to_owned();
    loop {
        if let Ok(Some(parsed)) = manifest_table(source, tables, &at) {
            if manifest::is_workspace(&parsed.table) {
                return Some(parsed);
            }
        }
        if at.is_empty() {
            return None;
        }
        at = dirname(&at).to_owned();
    }
}

/// The directories of `dirs` whose manifests alone do not prove a workspace membership. This is the check without
/// `cargo metadata` (#1989): a crate is proven when no workspace manifest is above it, when it holds the workspace, or
/// when the workspace names it in `members` (a name, or `<directory>/*`) and has no `exclude`.
pub(crate) fn unproven_members<'a>(source: &mut SourceTree, dirs: &[&'a str]) -> Vec<&'a str> {
    let mut tables = BTreeMap::new();
    let mut unproven = Vec::new();
    for dir in dirs {
        let Some(above) = workspace_manifest(source, &mut tables, dir) else {
            continue;
        };
        let table = &above.table;
        let relative = dir
            .strip_prefix(above.dir.as_str())
            .map(|r| r.trim_start_matches('/'));
        let listed = manifest::get(table, &["workspace", "members"]);
        let names = |entry: &toml::Value| -> Option<bool> {
            let entry = entry.text()?;
            let relative = relative?;
            Some(match entry.strip_suffix("/*") {
                Some(parent) => dirname(relative) == parent,
                None => relative == entry,
            })
        };
        let named = match listed {
            Some(toml::Value::Array(all)) => all.iter().any(|e| names(e) == Some(true)),
            _ => false,
        };
        let excluded = manifest::get(table, &["workspace", "exclude"]).is_some();
        if relative != Some("") && !(named && !excluded) {
            unproven.push(*dir);
        }
    }
    unproven
}

impl Workspace {
    /// The module and file that other crates reach in the crate `package`, when it is in the
    /// workspace and has a library or a main binary.
    pub(crate) fn primary_of(&self, package: &str) -> Option<&Root> {
        self.primaries.get(package)?.as_ref()
    }

    /// The module and file that `krate` reaches through its dependency `package`: only the
    /// scanned member at the directory that its manifest names. A path outside the scan, a
    /// registry entry or a path that the scan does not hold is no member.
    pub(crate) fn member_of(&self, krate: &Crate, package: &str) -> Option<&Root> {
        let dir = krate.manifest.paths.get(package)?.as_deref()?;
        self.crates
            .iter()
            .find(|member| member.dir == dir && member.ident == package)?
            .primary
            .as_ref()
    }

    /// Add the package of one manifest, with the edition and the dependencies of its workspace.
    fn member(
        &mut self,
        source: &mut SourceTree,
        tables: &mut BTreeMap<String, Option<Rc<Parsed>>>,
        (dir, parsed): (&str, &Parsed),
        files: &[String],
        namespace: &str,
    ) {
        let above = workspace_manifest(source, tables, dir);
        let dependencies = above
            .as_ref()
            .map(|above| manifest::workspace_dependencies(&above.table))
            .unwrap_or_default();
        let workspace_dir = above.as_ref().map(|above| above.dir.as_str());
        let Some(mut read) = manifest::read(&parsed.table, &dependencies, (dir, workspace_dir))
        else {
            return;
        };
        if read.edition.is_none() {
            read.edition = above
                .as_ref()
                .and_then(|above| manifest::workspace_edition(&above.table));
        }
        let registry = crate::registry::read(
            source,
            (dir, &parsed.table),
            above.as_ref().map(|p| (p.dir.as_str(), &p.table)),
            &read,
        );
        self.add(dir, read, registry, &parsed.text, files, namespace);
    }

    fn add(
        &mut self,
        dir: &str,
        manifest: Manifest,
        registry: crate::registry::Registry,
        text: &str,
        files: &[String],
        namespace: &str,
    ) {
        if let Some(name) = &manifest.lib_name {
            let reason = format!(
                "The library name {name} differs from the package name {}: a path to it is not read",
                manifest.package
            );
            self.problems.push(Problem {
                reason,
                file: join(dir, "Cargo.toml"),
            });
        }
        for reason in &manifest.unknown {
            self.problems.push(Problem {
                reason: format!("{reason} in {}", manifest.package),
                file: join(dir, "Cargo.toml"),
            });
        }
        let package = ident(&manifest.package);
        self.missing_roots(&manifest, dir, files);
        let mut targets = declared(&manifest, dir, files);
        // A target inside the crate directory is the owner of its file; a shared one comes last.
        targets.sort_by_key(|(_, rel)| (!within(dir, rel), rel.clone()));
        let mut roots = Vec::new();
        let mut primary = None;
        let has_lib = targets
            .iter()
            .any(|(target, _)| target.kind == TargetKind::Lib);
        // Without a library one binary is the main one: the binary with the name of the package, else
        // the binary of `src/main.rs`. Two roots must not get one module name.
        let main_bin = (!has_lib).then(|| {
            let bin = |(target, _): &&(Target, String)| target.kind == TargetKind::Bin;
            let named = targets
                .iter()
                .filter(bin)
                .position(|(t, _)| t.name == manifest.package);
            named.or_else(|| {
                targets
                    .iter()
                    .filter(bin)
                    .position(|(t, _)| is_default_main(&t.path))
            })
        });
        let mut bins = 0;
        for (target, rel) in targets {
            let bin = target.kind == TargetKind::Bin;
            let main = target.kind == TargetKind::Lib || (bin && main_bin == Some(Some(bins)));
            bins += usize::from(bin);
            let name = if main {
                package.clone()
            } else {
                secondary(&package, &target)
            };
            let root = Root {
                module: format!("{namespace}.{name}"),
                rel,
                test: target.kind.is_test(),
                binary: bin || target.kind == TargetKind::Build,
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

    /// A path that the manifest names and the listing does not hold: the file is missing, or the
    /// walk skipped its directory (build output). Either way its facts are missing: a gap.
    fn missing_roots(&mut self, manifest: &Manifest, dir: &str, files: &[String]) {
        let build = manifest.build.iter().flatten();
        let named = manifest
            .lib_path
            .iter()
            .chain(manifest.bins.iter().map(|bin| &bin.path))
            .chain(manifest.extra.iter().map(|target| &target.path))
            .chain(build);
        for path in named {
            let Some(rel) = normalize(&join(dir, path)).filter(|rel| !files.contains(rel)) else {
                continue;
            };
            let reason =
                format!("The manifest names a source file that the scan did not list: {rel}");
            self.unlisted_root = true;
            self.problems.push(Problem {
                reason,
                file: join(dir, "Cargo.toml"),
            });
        }
    }

    fn duplicates(&mut self) {
        for pair in self.crates.windows(2) {
            if pair[0].ident == pair[1].ident {
                let reason = format!("Two crates have the name {}", pair[0].ident);
                self.problems.push(Problem {
                    reason,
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

/// Whether a manifest path is the default root file of a binary. A bin with that path is the main
/// binary of a package without a library, whatever its name: `fd-find` names its bin `fd`.
fn is_default_main(path: &str) -> bool {
    path.trim_start_matches("./") == "src/main.rs"
}

/// The module name of a target that is not the main one: `crate.bin_tool`, `crate.build_script`.
fn secondary(package: &str, target: &Target) -> String {
    let name: String = target
        .name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    match target.kind {
        TargetKind::Build => format!("{package}.build_script"),
        kind => format!("{package}.{}_{name}", kind.word()),
    }
}

/// The targets that the manifest names and the files that Cargo finds by its conventions,
/// each with its path relative to the source tree. A target whose file is missing is left out;
/// the missing file is a gap in the walk, not here.
fn declared(manifest: &Manifest, dir: &str, files: &[String]) -> Vec<(Target, String)> {
    let mut targets: Vec<Target> = Vec::new();
    let lib = manifest
        .lib_path
        .clone()
        .unwrap_or_else(|| "src/lib.rs".to_owned());
    targets.push(Target {
        kind: TargetKind::Lib,
        name: manifest.package.clone(),
        path: lib,
    });
    targets.extend(manifest.bins.iter().cloned());
    targets.extend(manifest.extra.iter().cloned());
    // A `[[bin]]` that names `src/main.rs` replaces the default binary of the package (#1952).
    if !manifest.bins.iter().any(|bin| is_default_main(&bin.path)) {
        targets.push(Target {
            kind: TargetKind::Bin,
            name: manifest.package.clone(),
            path: "src/main.rs".to_owned(),
        });
    }
    for (kind, folder) in [
        (TargetKind::Bin, "src/bin"),
        (TargetKind::Test, "tests"),
        (TargetKind::Example, "examples"),
        (TargetKind::Bench, "benches"),
    ] {
        targets.extend(discovered(kind, folder, &join(dir, folder), files));
    }
    match &manifest.build {
        Some(Some(path)) => targets.push(Target {
            kind: TargetKind::Build,
            name: "build".to_owned(),
            path: path.clone(),
        }),
        Some(None) => targets.push(Target {
            kind: TargetKind::Build,
            name: "build".to_owned(),
            path: "build.rs".to_owned(),
        }),
        None => {}
    }
    let mut seen = Vec::new();
    let mut resolved = Vec::new();
    for target in targets {
        let Some(rel) = normalize(&join(dir, &target.path)) else {
            continue;
        };
        if files.contains(&rel) && !seen.contains(&rel) {
            seen.push(rel.clone());
            resolved.push((target, rel));
        }
    }
    resolved
}

/// The targets that Cargo finds in `folder`: `folder/name.rs` and `folder/name/main.rs`.
fn discovered(kind: TargetKind, folder: &str, below: &str, files: &[String]) -> Vec<Target> {
    let prefix = format!("{below}/");
    let mut found = Vec::new();
    for file in files {
        let Some(rest) = file.strip_prefix(&prefix) else {
            continue;
        };
        let name = match rest.split('/').collect::<Vec<_>>()[..] {
            [leaf] => leaf.strip_suffix(".rs"),
            [name, "main.rs"] => Some(name),
            _ => None,
        };
        if let Some(name) = name {
            let path = rest.to_owned();
            found.push(Target {
                kind,
                name: name.to_owned(),
                path: format!("{folder}/{path}"),
            });
        }
    }
    found
}

#[cfg(test)]
#[path = "../tests/unit/crates_tests.rs"]
mod tests;
