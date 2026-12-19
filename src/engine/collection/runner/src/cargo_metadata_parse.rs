// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Typed decoding of `cargo metadata --no-deps --format-version 1` JSON (#2914).

use std::collections::BTreeMap;
use std::path::Path;

use archkeel_facts::cargo::{
    CargoDependency, CargoDependencyKind, CargoEdition, CargoPackage, CargoTarget, CargoTargetKind,
    CargoWorkspace,
};
use serde::Deserialize;
use serde_json::Value;

pub(super) fn slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn rel_to_root(path: &Path, real_root: &Path) -> Option<String> {
    let candidate = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    Some(
        slash(candidate.strip_prefix(real_root).ok()?)
            .trim_matches('/')
            .to_owned(),
    )
}

#[derive(Deserialize)]
pub(super) struct RawWorkspace {
    workspace_root: String,
    workspace_members: Vec<String>,
    packages: Vec<RawPackage>,
}

#[derive(Deserialize)]
struct RawPackage {
    id: String,
    name: String,
    #[serde(default)]
    version: String,
    edition: Option<String>,
    manifest_path: String,
    #[serde(default)]
    targets: Vec<RawTarget>,
    #[serde(default)]
    dependencies: Vec<RawDependency>,
    #[serde(default)]
    features: BTreeMap<String, Value>,
    metadata: Option<Value>,
}

#[derive(Deserialize)]
struct RawTarget {
    name: String,
    src_path: Option<String>,
    #[serde(default)]
    kind: Vec<String>,
    #[serde(default)]
    crate_types: Vec<String>,
}

#[derive(Deserialize)]
struct RawDependency {
    name: String,
    rename: Option<String>,
    kind: Option<String>,
    path: Option<String>,
    source: Option<String>,
    #[serde(default)]
    req: String,
    registry: Option<String>,
}

impl RawWorkspace {
    pub(super) fn into_workspace(self, repo_root: Option<&Path>) -> CargoWorkspace {
        let root_dir = self.workspace_root.replace('\\', "/");
        let rel_dir = repo_root.and_then(|r| rel_to_root(Path::new(&root_dir), r));
        let packages = self
            .packages
            .into_iter()
            .map(|p| p.into_package(repo_root))
            .collect();
        CargoWorkspace {
            root_dir,
            rel_dir,
            workspace_members: self.workspace_members,
            packages,
        }
    }
}

impl RawPackage {
    fn into_package(self, repo_root: Option<&Path>) -> CargoPackage {
        let manifest_path = self.manifest_path.replace('\\', "/");
        let edition = match self.edition.as_deref() {
            Some("2015") | None => CargoEdition::Rust2015,
            Some("2018") => CargoEdition::Rust2018,
            Some("2021") => CargoEdition::Rust2021,
            Some("2024") => CargoEdition::Rust2024,
            Some(other) => CargoEdition::Unknown(other.to_owned()),
        };
        CargoPackage {
            id: self.id,
            name: self.name,
            version: self.version,
            edition,
            dir: repo_root.and_then(|r| {
                Path::new(&manifest_path)
                    .parent()
                    .and_then(|p| rel_to_root(p, r))
            }),
            manifest_path,
            targets: self
                .targets
                .into_iter()
                .filter_map(|t| t.into_target(repo_root))
                .collect(),
            dependencies: self
                .dependencies
                .into_iter()
                .map(|d| d.into_dep(repo_root))
                .collect(),
            features: self.features.into_keys().collect(),
            declares_test_features: self
                .metadata
                .and_then(|m| m.get("archkeel")?.get("test-features").cloned())
                .is_some(),
        }
    }
}

impl RawTarget {
    fn into_target(self, repo_root: Option<&Path>) -> Option<CargoTarget> {
        let src_path = self.src_path?.replace('\\', "/");
        let kinds: Vec<CargoTargetKind> = self
            .kind
            .iter()
            .map(|k| match k.as_str() {
                "lib" | "rlib" | "dylib" | "cdylib" | "staticlib" => CargoTargetKind::Lib,
                "proc-macro" => CargoTargetKind::ProcMacro,
                "bin" => CargoTargetKind::Bin,
                "test" => CargoTargetKind::Test,
                "example" => CargoTargetKind::Example,
                "bench" => CargoTargetKind::Bench,
                "custom-build" => CargoTargetKind::CustomBuild,
                _ => CargoTargetKind::Other,
            })
            .collect();
        let proc_macro = kinds.contains(&CargoTargetKind::ProcMacro)
            || self.crate_types.iter().any(|c| c == "proc-macro");
        Some(CargoTarget {
            name: self.name,
            kinds,
            proc_macro,
            rel_path: repo_root.and_then(|r| rel_to_root(Path::new(&src_path), r)),
            src_path,
        })
    }
}

impl RawDependency {
    fn into_dep(self, repo_root: Option<&Path>) -> CargoDependency {
        let path = self.path.map(|s| s.replace('\\', "/"));
        CargoDependency {
            name: self.name,
            rename: self.rename,
            kind: match self.kind.as_deref() {
                Some("dev") => CargoDependencyKind::Dev,
                Some("build") => CargoDependencyKind::Build,
                _ => CargoDependencyKind::Normal,
            },
            dir: path
                .as_deref()
                .zip(repo_root)
                .and_then(|(p, r)| rel_to_root(Path::new(p), r)),
            path,
            source: self.source,
            req: self.req,
            registry: self.registry,
        }
    }
}
