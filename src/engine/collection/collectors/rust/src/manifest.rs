// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the collector reads from one `Cargo.toml`: the package name, the files that start a
//! module tree, the names that source can use for a crate, and the declared features.
//!
//! A dependency that the manifest declares is a crate edge itself (AD-335, amendment of
//! 2026-11-10): a crate can use another crate only if its manifest declares it, so the declared
//! dependency is a sound over-approximation of what source uses, also when source hides the use
//! in a macro or a generated token. A table or a form that this reader does not know is UNKNOWN.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_source::paths::{join, normpath};

use crate::toml::{Table, Value};

/// Which build of the crate a dependency belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    Normal,
    Dev,
    Build,
}

impl Kind {
    /// The name of the section as Cargo writes it.
    pub(crate) fn section(self) -> &'static str {
        match self {
            Kind::Normal => "dependencies",
            Kind::Dev => "dev-dependencies",
            Kind::Build => "build-dependencies",
        }
    }
}

/// The sections that declare a dependency. Cargo still reads the underscore forms of the dev and
/// the build section (deprecated, edition 2021 and before).
pub(crate) const DEPENDENCY_SECTIONS: [(&str, Kind); 5] = [
    ("dependencies", Kind::Normal),
    ("dev-dependencies", Kind::Dev),
    ("dev_dependencies", Kind::Dev),
    ("build-dependencies", Kind::Build),
    ("build_dependencies", Kind::Build),
];

/// One dependency of one manifest: the key as written, the package it stands for and its kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Declared {
    pub key: String,
    pub package: String,
    pub kind: Kind,
}

/// The name of a crate as source writes it: `-` becomes `_`.
pub(crate) fn ident(name: &str) -> String {
    name.replace('-', "_")
}

/// What Cargo builds from a target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TargetKind {
    Lib,
    Bin,
    Test,
    Example,
    Bench,
    Build,
}

impl TargetKind {
    /// The word in a module name, as Cargo writes it.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Lib => "lib",
            Self::Bin => "bin",
            Self::Test => "test",
            Self::Example => "example",
            Self::Bench => "bench",
            Self::Build => "build",
        }
    }

    /// Cargo builds `tests/`, `benches/` and `examples/` targets for tests only.
    pub(crate) fn is_test(self) -> bool {
        matches!(self, Self::Test | Self::Bench | Self::Example)
    }
}

/// The target of one module tree, as the manifest declares it or Cargo finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub kind: TargetKind,
    pub name: String,
    /// Relative to the directory of the manifest.
    pub path: String,
}

/// Where one written `path` dependency leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Destination {
    /// A directory of the source tree; the root is `""`.
    Dir(String),
    /// Two dependency sections give the same key different destinations.
    Ambiguous,
}

#[derive(Clone, Debug)]
pub(crate) struct Manifest {
    pub package: String,
    /// The `[lib] name` when it differs from the package name; source uses this name.
    pub lib_name: Option<String>,
    pub lib_path: Option<String>,
    pub bins: Vec<Target>,
    /// The `[[test]]`, `[[bench]]` and `[[example]]` entries that name a `path`. Cargo finds the
    /// others by their directory, so only a named path adds a root.
    pub extra: Vec<Target>,
    /// `None` when `build = false`; the path of the script when the key is a string.
    pub build: Option<Option<String>>,
    /// The name that source writes, and the package it stands for.
    pub dependencies: BTreeMap<String, String>,
    /// Each declared dependency, in the order of the sections and of the names.
    pub declared: Vec<Declared>,
    /// The keys that only a registry or git entry names. Cargo fetches them from elsewhere,
    /// so a crate of the workspace with the same name is not their target.
    pub remote: BTreeSet<String>,
    /// The destination of each `path` dependency by its written key (as source writes it).
    pub paths: BTreeMap<String, Destination>,
    /// What the reader does not know in the dependency tables: each one makes the crate UNKNOWN.
    pub unknown: Vec<String>,
    pub features: BTreeSet<String>,
    /// Only Cargo evidence can identify which features the production scan can omit.
    pub declares_test_features: bool,
    pub edition: Edition,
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
            Edition::Rust2018 | Edition::Rust2021 | Edition::Rust2024
        )
    }
}

pub(crate) fn get<'a>(table: &'a Table, path: &[&str]) -> Option<&'a Value> {
    let (last, parents) = path.split_last()?;
    let mut table = table;
    for key in parents {
        table = table.get(*key)?.table()?;
    }
    table.get(*last)
}

fn text<'a>(table: &'a Table, path: &[&str]) -> Option<&'a str> {
    get(table, path)?.text()
}

/// The `[workspace.dependencies]` table of a workspace manifest, empty when there is none.
pub(crate) fn workspace_dependencies(table: &Table) -> Table {
    get(table, &["workspace", "dependencies"])
        .and_then(Value::table)
        .cloned()
        .unwrap_or_default()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ::serde::Serialize, ::serde::Deserialize)]
pub(crate) enum Edition {
    Rust2015,
    Rust2018,
    Rust2021,
    Rust2024,
    Unknown,
}

fn edition(table: &Table, workspace: Option<&Table>, unknown: &mut Vec<String>) -> Edition {
    let Some(value) = get(table, &["package", "edition"]) else {
        return Edition::Rust2015;
    };
    let inherited = get(table, &["package", "edition", "workspace"]) == Some(&Value::Boolean(true));
    let year = if inherited {
        workspace.and_then(|table| text(table, &["workspace", "package", "edition"]))
    } else {
        value.text()
    };
    match year {
        Some("2015") => Edition::Rust2015,
        Some("2018") => Edition::Rust2018,
        Some("2021") => Edition::Rust2021,
        Some("2024") => Edition::Rust2024,
        _ => {
            unknown.push(match year {
                Some(year) => format!("Unsupported Rust edition: {year}"),
                None if inherited => "Missing workspace.package.edition".to_owned(),
                None => "Invalid package.edition".to_owned(),
            });
            Edition::Unknown
        }
    }
}

pub(crate) fn is_workspace(table: &Table) -> bool {
    table.contains_key("workspace")
}

/// The package of a manifest, or `None` for a virtual workspace.
/// `dir` is the directory of the manifest and `workspace_dir` the one of its workspace manifest.
pub(crate) fn read(
    table: &Table,
    workspace: Option<&Table>,
    (dir, workspace_dir): (&str, Option<&str>),
) -> Option<Manifest> {
    let package = text(table, &["package", "name"])?.to_owned();
    let lib_name = text(table, &["lib", "name"])
        .filter(|name| *name != package && *name != ident(&package))
        .map(str::to_owned);
    let mut dependencies = BTreeMap::new();
    let mut declared = Vec::new();
    let mut unknown = unknown_tables(table);
    let edition = edition(table, workspace, &mut unknown);
    let shared = workspace.map(workspace_dependencies).unwrap_or_default();
    let (mut local, mut remote) = (BTreeSet::new(), BTreeSet::new());
    let mut paths: BTreeMap<String, Destination> = BTreeMap::new();
    for (name, value, kind) in dependency_entries(table) {
        if !matches!(value, Value::Text(_) | Value::Table(_)) {
            unknown.push(format!(
                "A dependency has a form that the reader does not know: {name}"
            ));
        }
        let package = package_of(name, value, &shared);
        let key = ident(name);
        match locality(value, shared.get(name)) {
            Locality::Local => local.insert(key.clone()),
            Locality::Remote => remote.insert(key.clone()),
            Locality::Missing => {
                unknown.push(format!(
                    "A dependency of the workspace has no entry in [workspace.dependencies]: {name}"
                ));
                local.insert(key.clone())
            }
        };
        let destination =
            dependency_dir(value, shared.get(name), (dir, workspace_dir)).map(Destination::Dir);
        if let Some(previous) = dependencies.insert(key.clone(), package.clone()) {
            if previous != package || paths.get(&key) != destination.as_ref() {
                local.insert(key.clone());
                paths.insert(key, Destination::Ambiguous);
            }
        } else if let Some(found) = destination {
            paths.insert(key, found);
        }
        declared.push(Declared {
            key: name.clone(),
            package,
            kind,
        });
    }
    let mut features: BTreeSet<String> = get(table, &["features"])
        .and_then(Value::table)
        .map(|features| features.keys().cloned().collect())
        .unwrap_or_default();
    features.extend(dependencies.keys().cloned());
    Some(Manifest {
        lib_name,
        lib_path: text(table, &["lib", "path"]).map(str::to_owned),
        bins: bins(table, &package),
        extra: extra_targets(table),
        build: build(table),
        package,
        dependencies,
        declared,
        remote: remote.difference(&local).cloned().collect(),
        paths,
        unknown,
        features,
        declares_test_features: get(table, &["package", "metadata", "archkeel", "test-features"])
            .is_some(),
        edition,
        proc_macro: get(table, &["lib", "proc-macro"]) == Some(&Value::Boolean(true)),
    })
}

fn build(table: &Table) -> Option<Option<String>> {
    match get(table, &["package", "build"]) {
        Some(Value::Text(path)) => Some(Some(path.clone())),
        Some(Value::Boolean(false)) => None,
        _ => Some(None),
    }
}

fn bins(table: &Table, package: &str) -> Vec<Target> {
    let Some(Value::Array(items)) = get(table, &["bin"]) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(Value::table)
        .filter_map(|bin| {
            let name = bin.get("name")?.text()?.to_owned();
            let path = match bin.get("path").and_then(Value::text) {
                Some(path) => path.to_owned(),
                None if name == package => "src/main.rs".to_owned(),
                None => format!("src/bin/{name}.rs"),
            };
            Some(Target {
                kind: TargetKind::Bin,
                name,
                path,
            })
        })
        .collect()
}

/// The `[[test]]`, `[[bench]]` and `[[example]]` entries that name a `path`.
fn extra_targets(table: &Table) -> Vec<Target> {
    let mut found = Vec::new();
    for (kind, key) in [
        (TargetKind::Test, "test"),
        (TargetKind::Bench, "bench"),
        (TargetKind::Example, "example"),
    ] {
        let Some(Value::Array(items)) = get(table, &[key]) else {
            continue;
        };
        for entry in items.iter().filter_map(Value::table) {
            let (Some(name), Some(path)) = (
                entry.get("name").and_then(Value::text),
                entry.get("path").and_then(Value::text),
            ) else {
                continue;
            };
            found.push(Target {
                kind,
                name: name.to_owned(),
                path: path.to_owned(),
            });
        }
    }
    found
}

/// Each entry of each dependency section, also below `[target.<name>.<section>]`.
pub(crate) fn dependency_entries(table: &Table) -> Vec<(&String, &Value, Kind)> {
    let mut tables: Vec<&Table> = vec![table];
    if let Some(targets) = table.get("target").and_then(Value::table) {
        tables.extend(targets.values().filter_map(Value::table));
    }
    let mut found = Vec::new();
    for scope in tables {
        for (section, kind) in DEPENDENCY_SECTIONS {
            if let Some(entries) = scope.get(section).and_then(Value::table) {
                found.extend(entries.iter().map(|(name, value)| (name, value, kind)));
            }
        }
    }
    found
}

/// A key that looks like a dependency table and is none that Cargo reads. The reader never skips
/// it: a crate that holds one is UNKNOWN.
fn unknown_tables(table: &Table) -> Vec<String> {
    let known = |key: &str| {
        DEPENDENCY_SECTIONS
            .iter()
            .any(|(section, _)| *section == key)
    };
    let like = |key: &str| (key.contains("depend") || key.contains("deps")) && !known(key);
    let mut found: Vec<String> = table
        .keys()
        .filter(|key| like(key))
        .map(|key| format!("A dependency table that the reader does not know: [{key}]"))
        .collect();
    if let Some(targets) = table.get("target").and_then(Value::table) {
        for (name, scope) in targets {
            let keys = scope.table().into_iter().flat_map(Table::keys);
            found.extend(keys.filter(|key| like(key)).map(|key| {
                format!("A dependency table that the reader does not know: [target.{name}.{key}]")
            }));
        }
    }
    found
}

/// Where Cargo takes a dependency from.
enum Locality {
    /// A `path` entry, own or inherited from `[workspace.dependencies]`.
    Local,
    /// A registry entry (a version only) or a git entry.
    Remote,
    /// `workspace = true` and no entry of that name in the workspace: the source is not known.
    Missing,
}

/// The directory that a `path` dependency names, relative to the source tree: an own path from
/// the crate, an inherited one from the workspace. `None` without a path, or outside the tree.
fn dependency_dir(
    value: &Value,
    inherited: Option<&Value>,
    (dir, workspace_dir): (&str, Option<&str>),
) -> Option<String> {
    let entry = value.table()?;
    if let Some(path) = entry.get("path").and_then(Value::text) {
        return tree_dir(&join(dir, path));
    }
    entry.get("workspace")?;
    let path = inherited?.table()?.get("path")?.text()?;
    tree_dir(&join(workspace_dir?, path))
}

/// A directory of the source tree, with the root as `""` like the `dir` of a root crate.
fn tree_dir(path: &str) -> Option<String> {
    crate::paths::normalize(path)
        .or_else(|| (!path.starts_with('/') && normpath(path) == ".").then(String::new))
}

fn locality(value: &Value, inherited: Option<&Value>) -> Locality {
    let Some(entry) = value.table() else {
        return Locality::Remote;
    };
    if entry.contains_key("path") {
        return Locality::Local;
    }
    if !entry.contains_key("workspace") {
        return Locality::Remote;
    }
    match inherited {
        Some(Value::Table(shared)) if shared.contains_key("path") => Locality::Local,
        Some(_) => Locality::Remote,
        None => Locality::Missing,
    }
}

/// The package behind a dependency name: `package = "x"` renames it, and `workspace = true`
/// reads the entry of the workspace.
fn package_of(name: &str, value: &Value, workspace: &Table) -> String {
    let own = value.table();
    let inherited = own
        .filter(|entry| entry.contains_key("workspace"))
        .and_then(|_| workspace.get(name))
        .and_then(Value::table);
    [own, inherited]
        .into_iter()
        .flatten()
        .find_map(|entry| entry.get("package")?.text())
        .map_or_else(|| ident(name), ident)
}

#[cfg(test)]
#[path = "../tests/unit/manifest_tests.rs"]
mod tests;
