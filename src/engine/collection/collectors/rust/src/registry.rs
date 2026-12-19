// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Lock facts for bounded library models, built from typed `CargoLockFile` and `CargoOverrides`
//! supplied by `archkeel-runner` (AD-774, #2914). No TOML parsing happens here.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_facts::cargo::{CargoCited, CargoLockFile, CargoOverrides, CargoPackage};

use crate::manifest_lines::ident;

const CRATES_IO_SOURCE: &str = "registry+https://github.com/rust-lang/crates.io-index";

#[derive(Clone, Debug, Default)]
pub(crate) struct Registry {
    pub direct: BTreeSet<String>,
    packages: BTreeMap<String, Locked>,
    /// The locked packages whose proof a setting of the repository withholds, with the setting.
    pub withheld: BTreeMap<String, CargoCited>,
}

impl Registry {
    /// Whether this registry has any proven locked package.
    pub(crate) fn has_packages(&self) -> bool {
        !self.packages.is_empty()
    }

    /// The version of a uniquely locked registry package.
    pub(crate) fn version(&self, package: &str) -> Option<&str> {
        self.packages
            .get(package)
            .map(|locked| locked.version.as_str())
    }

    /// Whether the named locked package depends on the named implementation.
    pub(crate) fn depends_on(&self, package: &str, dependency: &str) -> bool {
        self.packages
            .get(package)
            .is_some_and(|locked| locked.dependencies.contains(dependency))
    }

    /// Withhold the proof of each locked package that a setting of `overrides` can change.
    pub(crate) fn withhold(&mut self, overrides: &CargoOverrides) {
        let names: Vec<String> = self.packages.keys().cloned().collect();
        for name in names {
            if let Some(cited) = overrides.packages.get(&name).or(overrides.all.as_ref()) {
                self.packages.remove(&name);
                self.withheld.entry(name).or_insert_with(|| cited.clone());
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Locked {
    pub version: String,
    pub dependencies: BTreeSet<String>,
}

fn locked_packages(lock: &CargoLockFile) -> BTreeMap<String, Locked> {
    let mut seen = BTreeSet::new();
    let mut duplicate = BTreeSet::new();
    let mut found = BTreeMap::new();
    for entry in &lock.packages {
        if !seen.insert(entry.name.as_str()) {
            duplicate.insert(entry.name.as_str());
        }
        let checksum = entry.checksum.as_deref().unwrap_or("");
        if entry.source.as_deref() != Some(CRATES_IO_SOURCE)
            || checksum.len() != 64
            || !checksum.bytes().all(|b| b.is_ascii_hexdigit())
        {
            continue;
        }
        if !entry.version.is_empty() {
            found.insert(
                entry.name.clone(),
                Locked {
                    version: entry.version.clone(),
                    dependencies: entry.dependencies.iter().cloned().collect(),
                },
            );
        }
    }
    found.retain(|name, _| !duplicate.contains(name.as_str()));
    found
}

fn version_matches(requirement: &str, locked: &str) -> bool {
    if let Some(exact) = requirement.strip_prefix('=') {
        return exact == locked;
    }
    let requirement = requirement.strip_prefix('^').unwrap_or(requirement);
    let parse = |s: &str| {
        s.split('.')
            .map(|part| part.parse::<u64>().ok().filter(|n| n.to_string() == part))
            .collect::<Option<Vec<_>>>()
    };
    let (Some(wanted), Some(actual)) = (parse(requirement), parse(locked)) else {
        return false;
    };
    !wanted.is_empty()
        && wanted.len() <= 3
        && actual.len() == 3
        && wanted[0] > 0
        && wanted[0] == actual[0]
        && wanted
            .iter()
            .zip(&actual)
            .find(|(a, b)| a != b)
            .is_none_or(|(a, b)| a < b)
}

/// Build the registry proof table for `pkg` from `CargoLockFile` and `CargoOverrides`.
pub(crate) fn from_cargo(
    pkg: &CargoPackage,
    lock: Option<&CargoLockFile>,
    overrides: &CargoOverrides,
) -> Registry {
    let Some(lock) = lock.filter(|lock| lock.supported_version) else {
        return Registry::default();
    };
    let parents: Vec<_> = lock
        .packages
        .iter()
        .filter(|entry| entry.name == pkg.name && entry.source.is_none())
        .collect();
    let [parent] = parents.as_slice() else {
        return Registry::default();
    };
    if pkg.version.is_empty() || pkg.version != parent.version {
        return Registry::default();
    }
    let reachable: BTreeSet<&str> = parent.dependencies.iter().map(String::as_str).collect();
    let packages = locked_packages(lock);
    let mut direct = BTreeSet::new();
    let mut rejected = BTreeSet::new();
    for dep in &pkg.dependencies {
        let written = ident(dep.rename.as_deref().unwrap_or(&dep.name));
        let is_crates_io = dep.path.is_none()
            && dep.registry.is_none()
            && dep
                .source
                .as_deref()
                .is_none_or(|source| source == CRATES_IO_SOURCE);
        let proven = is_crates_io
            && packages.get(&dep.name).is_some_and(|locked| {
                reachable.contains(dep.name.as_str()) && version_matches(&dep.req, &locked.version)
            });
        if proven {
            direct.insert(written);
        } else {
            rejected.insert(written);
        }
    }
    direct.retain(|key| !rejected.contains(key));
    let mut registry = Registry {
        direct,
        packages,
        withheld: BTreeMap::new(),
    };
    registry.withhold(overrides);
    registry
}
