// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Typed Cargo workspace metadata supplied by `archkeel-runner` (#2914).
//!
//! These types cross from `archkeel-runner` to `archkeel-rust-collector` on
//! `RustSettings` (`#[serde(skip)]`), keeping the wire request schema stable while
//! enforcing a single `cargo metadata` reader with no JSON re-parsing or TOML fallback.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// The three states of Cargo metadata attached to a Rust collection request.
///
/// `NotProvided` is the default so a caller that omits Cargo metadata gets `UNKNOWN`,
/// never an empty workspace.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CargoMetadataState {
    /// The caller did not supply Cargo metadata.
    #[default]
    NotProvided,
    /// `cargo metadata` could not run or rejected a manifest.
    Unavailable {
        /// Why Cargo metadata is unavailable (including `cargo --version` and stderr when available).
        cause: String,
        /// The concrete action the user can take to restore Cargo metadata.
        next_action: String,
    },
    /// Cargo metadata and non-manifest Cargo inputs for the scan.
    Available(CargoMetadataSnapshot),
}

/// Cargo inputs and explicit gaps prepared by `archkeel-runner` for one Rust scan.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CargoMetadataSnapshot {
    /// Git inputs and explicit Cargo targets. An unpacked oracle tree has no Git inventory.
    pub discovery_files: Option<BTreeSet<String>>,
    /// Version reported by `cargo --version` for the metadata query, when Cargo was invoked.
    pub cargo_version: Option<String>,
    /// Workspaces returned by `cargo metadata --no-deps --offline --format-version 1`.
    pub workspaces: Vec<CargoWorkspace>,
    /// Rejected manifests and unreadable Cargo settings. Other workspaces remain available.
    pub unread_configs: Vec<CargoProblem>,
    /// Repository settings that can replace registry crate identity proofs (AD-774).
    pub overrides: CargoOverrides,
    /// Parsed `Cargo.lock` summaries indexed by repository-relative workspace root.
    pub lock_files: Vec<CargoLockFile>,
}

/// One Cargo workspace from `cargo metadata --no-deps`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CargoWorkspace {
    /// Canonical workspace root path with `/` separators.
    pub root_dir: String,
    /// Repository-relative workspace root directory (`""` for root), when inside the scan root.
    pub rel_dir: Option<String>,
    /// Package IDs listed in `workspace_members`.
    pub workspace_members: Vec<String>,
    /// Packages reported by `cargo metadata`.
    pub packages: Vec<CargoPackage>,
}

/// One Cargo package reported by `cargo metadata`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CargoPackage {
    /// Unique package ID from `cargo metadata`.
    pub id: String,
    /// Package name as declared in Cargo.
    pub name: String,
    /// Package version resolved by Cargo.
    pub version: String,
    /// Rust edition resolved by Cargo.
    pub edition: CargoEdition,
    /// Path to `Cargo.toml` with `/` separators.
    pub manifest_path: String,
    /// Repository-relative manifest directory (`""` for root), when inside the scan root.
    pub dir: Option<String>,
    /// Targets reported by Cargo for this package.
    pub targets: Vec<CargoTarget>,
    /// Dependencies reported by Cargo for this package.
    pub dependencies: Vec<CargoDependency>,
    /// Feature names declared by this package.
    pub features: Vec<String>,
    /// Whether `package.metadata.archkeel.test-features` is present.
    pub declares_test_features: bool,
}

/// Rust edition reported by `cargo metadata`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CargoEdition {
    /// Edition 2015.
    Rust2015,
    /// Edition 2018.
    Rust2018,
    /// Edition 2021.
    #[default]
    Rust2021,
    /// Edition 2024.
    Rust2024,
    /// An edition string that this version of ArchKeel does not recognize.
    Unknown(String),
}

/// The kind of a Cargo target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CargoTargetKind {
    /// Library target (`lib`, `rlib`, `dylib`, `cdylib`, `staticlib`).
    Lib,
    /// Procedural macro target (`proc-macro`).
    ProcMacro,
    /// Binary target (`bin`).
    Bin,
    /// Integration test target (`test`).
    Test,
    /// Example target (`example`).
    Example,
    /// Benchmark target (`bench`).
    Bench,
    /// Build script target (`custom-build`).
    CustomBuild,
    /// Another Cargo target kind.
    Other,
}

/// One Cargo target reported by `cargo metadata`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CargoTarget {
    /// Target name from Cargo.
    pub name: String,
    /// Target kinds reported by Cargo.
    pub kinds: Vec<CargoTargetKind>,
    /// Whether this target builds as a `proc-macro`.
    pub proc_macro: bool,
    /// Source root path from Cargo with `/` separators.
    pub src_path: String,
    /// Repository-relative source root path, when inside the scan root.
    pub rel_path: Option<String>,
}

/// Which Cargo dependency section a dependency belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum CargoDependencyKind {
    /// `[dependencies]`.
    #[default]
    Normal,
    /// `[dev-dependencies]`.
    Dev,
    /// `[build-dependencies]`.
    Build,
}

/// One dependency reported by `cargo metadata`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CargoDependency {
    /// Real package name.
    pub name: String,
    /// Explicit rename (`package = ...` key in `Cargo.toml`), if any.
    pub rename: Option<String>,
    /// Dependency section kind.
    pub kind: CargoDependencyKind,
    /// Absolute path of a `path` dependency with `/` separators, if any.
    pub path: Option<String>,
    /// Repository-relative directory of a `path` dependency, when inside the scan root.
    pub dir: Option<String>,
    /// Source URI (registry/git), if not a path dependency.
    pub source: Option<String>,
    /// Version requirement string from Cargo.
    pub req: String,
    /// Alternate registry URI, if any.
    pub registry: Option<String>,
}

/// A Cargo configuration problem reported by `archkeel-runner`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CargoProblem {
    /// Repository-relative path of the file.
    pub file: String,
    /// Human-readable reason.
    pub reason: String,
}

/// A setting that withholds a lock-based identity proof: its file, line (0 when no line applies),
/// excerpt, and description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CargoCited {
    /// Repository-relative file or directory path.
    pub rel: String,
    /// 1-based line number, or 0 when no single line applies.
    pub line: i64,
    /// Trimmed excerpt of the cited line.
    pub excerpt: String,
    /// Description of the override setting.
    pub what: String,
}

/// Repository settings that can replace registry crate identity proofs (AD-774).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CargoOverrides {
    /// A setting that changes every registry crate.
    pub all: Option<CargoCited>,
    /// A setting that changes one registry crate, by package name.
    pub packages: BTreeMap<String, CargoCited>,
}

/// Parsed `Cargo.lock` data for one workspace root.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CargoLockFile {
    /// Repository-relative directory holding `Cargo.lock` (`""` for root).
    pub dir: String,
    /// Whether the lockfile format version is 3 or 4.
    pub supported_version: bool,
    /// Locked package entries.
    pub packages: Vec<CargoLockPackage>,
}

/// One `[[package]]` entry from `Cargo.lock`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CargoLockPackage {
    /// Package name.
    pub name: String,
    /// Locked version string.
    pub version: String,
    /// Source URI, absent for workspace members.
    pub source: Option<String>,
    /// Hex SHA-256 checksum, if present.
    pub checksum: Option<String>,
    /// Dependency names (first whitespace-delimited token of each lock entry).
    pub dependencies: Vec<String>,
}
