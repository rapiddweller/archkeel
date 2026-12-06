// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Compiler receipt configuration and refusal types.
//!
use std::path::PathBuf;

/// The name of the contract premise that the use of the facts needs. The contract crate has the same word
/// (`premise_word`); a test of the model crate holds them equal.
pub const PREMISE: &str = "rust_type_reach";

/// The most features, over all workspace members, that the matrix covers one by one. A workspace with more
/// features gets no facts: the producer never drops a configuration silently.
pub const MAX_FEATURES: usize = 16;

/// One Cargo configuration of the matrix that the facts cover.
#[derive(Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Config {
    /// No feature flag.
    #[default]
    Default,
    /// `--no-default-features`.
    NoDefaultFeatures,
    /// `--all-features`.
    AllFeatures,
    /// `--no-default-features --features <package>/<feature>`: one feature alone.
    Feature {
        /// The package of the workspace that has the feature.
        package: String,
        /// The name of the feature.
        feature: String,
    },
}

/// One verified-input candidate from Cargo and the external compiler driver.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct CompilerRun {
    /// The Cargo configuration used to build the units.
    pub config: Config,
    /// The private directory of this run's receipt files.
    pub dir: PathBuf,
    /// The units expected to have receipt files.
    pub units: Vec<String>,
}

/// One compiler analysis run and whether its unit list is complete.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct AnalysisRun {
    /// The receipts of the run.
    pub run: CompilerRun,
    /// Cargo and the receipt files account for the same units.
    pub complete: bool,
}

/// The compiler analysis configurations available for the indirect call inventory.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct AnalysisReceipts {
    /// The observed analysis runs.
    pub runs: Vec<AnalysisRun>,
    /// The configuration matrix was available.
    pub complete: bool,
    /// Time spent producing the analysis inventory.
    pub milliseconds: Option<u64>,
}

/// Compiler receipt locations and the identity that each receipt must prove.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct CompilerReceipts {
    /// The pinned compiler version and host.
    pub rustc: String,
    /// The host target of the build.
    pub target_triple: String,
    /// The digest of the external driver source.
    pub driver_sha256: String,
    /// The digest of the workspace lockfile.
    pub cargo_lock_sha256: String,
    /// Workspace member directories relative to the scan root, with a trailing slash.
    pub members: Vec<String>,
    /// Receipts from the check configurations.
    pub runs: Vec<CompilerRun>,
    /// Receipts from the compiler analysis (`cargo check --release`).
    pub analysis: AnalysisReceipts,
}

/// The three fixed configurations, in the order that the producer runs them. Each feature alone follows.
pub fn matrix() -> [Config; 3] {
    [
        Config::Default,
        Config::NoDefaultFeatures,
        Config::AllFeatures,
    ]
}

impl Config {
    /// The name that the driver writes in the `cfg` field of a `build` line.
    pub fn cfg_name(&self) -> String {
        match self {
            Config::Default => "default".to_string(),
            Config::NoDefaultFeatures => "no-default-features".to_string(),
            Config::AllFeatures => "all-features".to_string(),
            Config::Feature { package, feature } => format!("feature:{package}/{feature}"),
        }
    }

    /// The analysis uses the release profile, so it has a separate evidence scope from the check profile
    /// (`debug_assertions` differ).
    pub fn analysis_name(&self) -> String {
        format!("release:{}", self.cfg_name())
    }

    /// A name that is safe as a directory name.
    pub fn dir_name(&self) -> String {
        self.cfg_name().replace([':', '/'], "_")
    }
}

/// The part of the binding that a check found different.
pub enum Field {
    /// The first line of a facts file is not a `build` record, or there is no facts file.
    Build,
    /// The `schema` number is not one that this reader knows.
    Schema,
    /// The text of `rustc -vV`.
    Rustc,
    /// The SHA-256 of the driver source.
    DriverSha256,
    /// The target triple.
    TargetTriple,
    /// The name of the configuration.
    Cfg,
    /// The SHA-256 of `Cargo.lock`.
    CargoLockSha256,
    /// A `--cfg` that is no Cargo feature: the facts are of another configuration.
    CfgArgs,
    /// The facts exclude generated registrations that the scan includes.
    TestScope,
    /// An expected unit has no facts file, or its file names another unit. It holds the unit.
    Unit(String),
    /// A facts file has no `end` record, or the count of the `end` record is wrong. It holds the unit.
    End(String),
    /// A facts file names a source file under no workspace member (a path dependency that is no member). It holds the path.
    NonMember(String),
    /// A scanned source file whose hash differs from the one that rustc read. It holds the path.
    SourceFile(String),
}

impl Field {
    fn key(&self) -> (&'static str, Option<&str>) {
        match self {
            Field::Build => ("build", None),
            Field::Schema => ("schema", None),
            Field::Rustc => ("rustc", None),
            Field::DriverSha256 => ("driver_sha256", None),
            Field::TargetTriple => ("target_triple", None),
            Field::Cfg => ("cfg", None),
            Field::CargoLockSha256 => ("cargo_lock_sha256", None),
            Field::CfgArgs => ("cfg_args", None),
            Field::TestScope => ("test registration scope", None),
            Field::Unit(unit) => ("unit", Some(unit)),
            Field::End(unit) => ("end", Some(unit)),
            Field::NonMember(path) => ("non_member", Some(path)),
            Field::SourceFile(path) => ("source_file", Some(path)),
        }
    }

    /// The field as a short text.
    pub fn describe(&self) -> String {
        match self {
            Field::Unit(unit) => format!("unit {unit}"),
            Field::End(unit) => format!("end of unit {unit}"),
            Field::NonMember(path) => format!("file {path} is of no workspace member"),
            Field::SourceFile(path) => format!("file {path}"),
            _ => self.key().0.to_owned(),
        }
    }
}

closed! {
    /// The stable cause of an unavailable compiler fact.
    pub enum RefusalCause {
        /// The operator did not allow compiler builds.
        OperatorNotAllowed = "operator_not_allowed",
        /// The contract did not declare the compiler premise.
        MissingPremise = "missing_premise",
        /// The descriptor does not name a configuration.
        NoConfiguration = "no_configuration",
        /// A verified configuration does not give readable facts.
        FactsUnreadable = "facts_unreadable",
        /// The pinned toolchain is unavailable.
        ToolchainMissing = "toolchain_missing",
        /// The pinned toolchain has no rustc-dev component.
        RustcDevMissing = "rustc_dev_missing",
        /// The driver did not build.
        DriverBuildFailed = "driver_build_failed",
        /// Cargo could not check a configuration.
        CargoCheckFailed = "cargo_check_failed",
        /// The compiler facts do not bind to this scan.
        BindingMismatch = "binding_mismatch",
        /// The workspace has more features than the matrix accepts.
        TooManyFeatures = "too_many_features",
        /// Cargo metadata did not give the workspace members.
        MetadataFailed = "metadata_failed",
    }
}

/// A compiler facts refusal that the collector can record as a gap.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactsRefusal {
    /// The typed cause that the gap identity reads.
    pub cause: RefusalCause,
    /// The configuration or binding site, when the cause identifies one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
    /// The diagnostic for display only.
    pub message: String,
}

impl FactsRefusal {
    /// A refusal with no narrower site.
    pub fn new(cause: RefusalCause, message: impl Into<String>) -> Self {
        Self {
            cause,
            site: None,
            message: message.into(),
        }
    }
}

/// Why compiler facts are not available for a scan.
pub enum Unavailable {
    /// The pinned toolchain is not installed.
    ToolchainMissing,
    /// The pinned toolchain has no `rustc-dev` component.
    RustcDevMissing,
    /// The driver did not build.
    DriverBuildFailed,
    /// The cache could not supply a private receipt directory.
    Cache(std::io::Error),
    /// `cargo check` failed in this configuration.
    CargoCheckFailed(Config),
    /// A facts file does not match the scan.
    BindingMismatch(Field),
    /// The workspace members have this many features: more than `MAX_FEATURES`, so no configuration is dropped silently.
    TooManyFeatures(usize),
    /// `cargo metadata` failed or named no workspace member.
    MetadataFailed,
    /// A tool process could not start.
    SpawnFailed {
        /// The original stage-specific refusal.
        cause: Box<Unavailable>,
        /// The OS error from starting the process.
        error: std::io::Error,
    },
}

impl Unavailable {
    /// Carry the typed cause and stable site with the display text.
    pub fn refusal(&self) -> FactsRefusal {
        let (cause, site) = match self {
            Self::ToolchainMissing => (RefusalCause::ToolchainMissing, None),
            Self::RustcDevMissing => (RefusalCause::RustcDevMissing, None),
            Self::DriverBuildFailed => (RefusalCause::DriverBuildFailed, None),
            Self::Cache(_) => (RefusalCause::FactsUnreadable, None),
            Self::CargoCheckFailed(config) => {
                (RefusalCause::CargoCheckFailed, Some(config.cfg_name()))
            }
            Self::BindingMismatch(field) => {
                let (field, key) = field.key();
                let site = key.map_or_else(|| field.to_owned(), |key| format!("{field}:{key}"));
                (RefusalCause::BindingMismatch, Some(site))
            }
            Self::TooManyFeatures(_) => (RefusalCause::TooManyFeatures, None),
            Self::MetadataFailed => (RefusalCause::MetadataFailed, None),
            Self::SpawnFailed { cause, .. } => return cause.refusal(),
        };
        FactsRefusal {
            cause,
            site,
            message: self.describe(),
        }
    }

    /// One sentence that names the exact cause.
    pub fn describe(&self) -> String {
        match self {
            Unavailable::ToolchainMissing => {
                "the pinned Rust toolchain is not installed".to_string()
            }
            Unavailable::RustcDevMissing => {
                "the pinned Rust toolchain has no rustc-dev component".to_string()
            }
            Unavailable::DriverBuildFailed => "the rustc driver did not build".to_string(),
            Unavailable::Cache(error) => format!("the compiler facts cache failed: {error}"),
            Unavailable::CargoCheckFailed(config) => {
                format!(
                    "cargo check failed in the {} configuration",
                    config.cfg_name()
                )
            }
            Unavailable::TooManyFeatures(count) => format!(
                "the workspace members have {count} features: the matrix covers each feature alone up to {MAX_FEATURES}"
            ),
            Unavailable::MetadataFailed => "cargo metadata failed for the workspace".to_string(),
            Unavailable::SpawnFailed { cause, .. } => cause.describe(),
            Unavailable::BindingMismatch(field) => {
                format!("the facts do not match the scan: {}", field.describe())
            }
        }
    }
}
