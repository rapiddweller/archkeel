// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Rust prepares Cargo inputs and checks claims against scan settings.
use super::declared::DeclaredLanguage;
use super::interface::{CodeIndex, DetectedProject, DetectionInput, ProjectFiles};
use super::interface::{Producer, Registration, Scan, ScannedFile};
use super::project_files::{dir_or_dot, fallback_namespace, sanitize_identifier};
use crate::cargo_metadata::CargoMetadata;
use crate::config::Config;
use crate::config_scope::DeclaredScan;
use crate::entry_points::{scope, MAX_MANIFEST_BYTES};
use crate::observations::{ClaimFailure, Production};
use crate::refusal::{refused, Refusal};
use crate::repository::Root;
use crate::rustc_facts_preparation::{RustInputs, RustPlan};
use archkeel_facts::cargo::{CargoMetadataState, CargoPackage, CargoTargetKind, CargoWorkspace};
use archkeel_facts::data::entry_points::{
    EntryBasis, EntryEvidence, EntryKind, EntryPoint, EntryPoints,
};
use archkeel_facts::envelope::{Facts, Reply};
use archkeel_facts::language::Language;
use archkeel_facts::request::{Request, Resolver, RustSettings};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
pub(super) type Planning = RustPlan;

mod toolchain;

/// Handle one collection subprocess. Leave other command lines to Core.
pub fn run_collection_command(
    args: &[String],
    limit_memory: impl FnOnce(usize) -> std::io::Result<()>,
) -> Option<std::io::Result<()>> {
    use std::io::{self, Write};
    let [command] = args else { return None };
    match command.as_str() {
        crate::rust_navigation::RUST_NAVIGATION_WORKER => {
            Some(crate::rust_navigation::rust_navigation_worker(limit_memory))
        }
        "prepare-rustc-facts" => Some(
            crate::rustc_facts_preparation::prepare_rustc_facts()
                .map_err(|why| io::Error::other(why.to_string()))
                .and_then(|digest| writeln!(io::stdout().lock(), "{digest}")),
        ),
        _ => None,
    }
}

pub(crate) struct Rust;

impl Producer for Rust {
    fn toolchain(
        scope: &super::interface::Scope<'_>,
    ) -> Result<Option<super::interface::Contribution>, crate::refusal::Refusal> {
        toolchain::contribute(scope).map(Some)
    }
    type Detection = BTreeMap<PathBuf, String>;
    type Prepared = RustInputs;
    const REGISTRATION: Registration = Registration {
        manifests: &["Cargo.toml"],
        priority: 0,
        written_targets: true,
        features: archkeel_rust_collector::TEST_FEATURES,
        ..Registration::EXPLICIT_ROOTS
    };

    fn entry_points(
        root: &Root,
        manifest: Option<&str>,
        _: &[ScannedFile<'_>],
        resolver: Option<&Resolver>,
    ) -> Option<EntryPoints> {
        let mut found = EntryPoints::default();
        let scope = scope(manifest);
        let cargo = match resolver {
            Some(Resolver::Rust(settings)) => Some(&settings.cargo_metadata),
            _ => None,
        };
        let snapshot = match cargo {
            Some(CargoMetadataState::Available(snapshot)) => snapshot,
            Some(CargoMetadataState::Unavailable { cause, next_action }) => {
                found
                    .unread
                    .push(format!("{cause}. Next action: {next_action}"));
                return Some(found);
            }
            Some(CargoMetadataState::NotProvided) | None => {
                found
                    .unread
                    .push("Cargo metadata was not provided".to_owned());
                return Some(found);
            }
        };
        found.unread.extend(
            snapshot
                .unread_configs
                .iter()
                .map(|problem| format!("{}: {}", problem.file, problem.reason)),
        );
        let mut seen_manifests = BTreeSet::new();
        let mut seen_entries = BTreeSet::new();
        for workspace in &snapshot.workspaces {
            for pkg in member_packages(workspace) {
                record_package_bins(
                    root,
                    scope,
                    pkg,
                    &mut seen_manifests,
                    &mut seen_entries,
                    &mut found,
                );
            }
        }
        Some(found)
    }
    fn detect(
        fs: &Root,
        names: &mut Self::Detection,
        DetectionInput {
            base_dir, manifest, ..
        }: DetectionInput<'_>,
    ) -> Result<Option<DetectedProject>, Refusal> {
        let root_path = fs.path();
        let manifest_abs = root_path.join(manifest);
        let canon_manifest = manifest_abs
            .canonicalize()
            .map_err(|error| Refusal::project(format!("invalid {manifest}: {error}")))?;
        let meta = std::fs::metadata(&canon_manifest)
            .map_err(|error| Refusal::project(format!("invalid {manifest}: {error}")))?;
        if meta.len() > crate::repository::MAX_CONFIG_BYTES {
            return Err(refused("config", format!("{manifest} is too large")));
        }
        if !names.contains_key(&canon_manifest) {
            let mut cargo = CargoMetadata::new();
            let workspace = &cargo
                .read(&canon_manifest, Some(root_path))
                .map_err(|error| Refusal::project(error.display()))?
                .workspace;
            // Discovery needs only the names Cargo confirmed in this pass.
            for pkg in member_packages(workspace) {
                names.insert(PathBuf::from(&pkg.manifest_path), pkg.name.clone());
            }
            if workspace.root_dir.is_empty() && !names.contains_key(&canon_manifest) {
                return Ok(None);
            }
        }
        let namespace = names.get(&canon_manifest).map_or_else(
            || fallback_namespace(fs.root_name(), base_dir),
            |name| sanitize_identifier(name),
        );
        let root = dir_or_dot(base_dir);
        Ok(Some(DetectedProject {
            manifest: manifest.to_owned(),
            scan: DeclaredScan {
                language: DeclaredLanguage::Default(Language::Rust),
                roots: vec![root.clone()],
                namespace,
            },
            owned_roots: vec![root],
        }))
    }

    fn configure(_: &Config) -> Resolver {
        Resolver::Rust(RustSettings::default())
    }

    fn collect(inputs: Self::Prepared, request: Request, explorer: bool) -> Production {
        inputs.collect(request, explorer)
    }

    fn check(facts: &Facts, scanned: Option<Scan<'_>>) -> Result<(), ClaimFailure> {
        archkeel_rust_collector::check(
            facts,
            scanned.map(|scan| archkeel_rust_collector::LiveScan {
                root: scan.root,
                exclude_tests: scan.exclude_tests,
                code_index: scan.code_index,
            }),
        )
        .map_err(|reason| ClaimFailure::Producer {
            profile: facts.profile,
            reason,
        })
    }

    fn bind(_: &Root, _: &Reply) -> Result<(), Refusal> {
        Ok(())
    }

    fn code_index(resolver: &mut Resolver, _: Vec<String>, index: CodeIndex) {
        if let Resolver::Rust(settings) = resolver {
            settings.code_index = true;
            settings.analyzer = toolchain::navigation_enabled(index).then(|| {
                archkeel_facts::request::RustAnalyzer {
                    library: toolchain::rust_navigation_available(),
                    worker: Some(crate::rust_navigation::worker_command()),
                }
            });
        }
    }
}

fn member_packages(workspace: &CargoWorkspace) -> impl Iterator<Item = &CargoPackage> {
    let members: BTreeSet<_> = workspace.workspace_members.iter().collect();
    workspace
        .packages
        .iter()
        .filter(move |pkg| members.contains(&pkg.id))
}

fn record_package_bins(
    root: &Root,
    scope: Option<&str>,
    pkg: &CargoPackage,
    seen_manifests: &mut BTreeSet<String>,
    seen_entries: &mut BTreeSet<(String, String)>,
    found: &mut EntryPoints,
) {
    let Some(dir) = pkg.dir.as_deref() else {
        return;
    };
    if scope.is_some_and(|base| !archkeel_source::paths::within(base, dir)) {
        return;
    }
    let manifest_rel = if dir.is_empty() {
        "Cargo.toml".to_owned()
    } else {
        format!("{dir}/Cargo.toml")
    };
    if seen_manifests.insert(manifest_rel.clone()) {
        record_manifest_digest(root, &manifest_rel, found);
    }
    for target in pkg
        .targets
        .iter()
        .filter(|target| target.kinds.contains(&CargoTargetKind::Bin))
    {
        if !seen_entries.insert((manifest_rel.clone(), target.name.clone())) {
            continue;
        }
        found.entries.push(EntryPoint {
            kind: EntryKind::CargoBin,
            basis: EntryBasis::CargoTarget,
            name: target.name.clone(),
            target: target.rel_path.clone(),
            evidence: EntryEvidence {
                path: manifest_rel.clone(),
                key: Some(format!("target.bin={}", target.name)),
            },
        });
    }
}

fn record_manifest_digest(root: &Root, manifest_rel: &str, found: &mut EntryPoints) {
    match root.read(manifest_rel, MAX_MANIFEST_BYTES) {
        Ok(Some((identity, bytes))) if identity == manifest_rel => {
            found.manifest_digests.insert(
                manifest_rel.to_owned(),
                archkeel_facts::identity::sha256_hex(&bytes),
            );
        }
        Ok(Some(_)) => {}
        Ok(None) => found.unread.push(format!("{manifest_rel}: cannot be read")),
        Err(_) => found.unread.push(format!(
            "{manifest_rel}: more than {MAX_MANIFEST_BYTES} bytes"
        )),
    }
}

/// Populate `cargo_metadata` via the single manifest reader and encode a Rust collector reply
/// for the `rust-facts-oracle` test example (never compiled in default/release builds).
#[cfg(feature = "oracle")]
#[doc(hidden)]
pub fn oracle_encoded_reply(
    request: &mut archkeel_facts::request::RustRequest,
    version: archkeel_facts::protocol::Version,
) -> Result<Vec<u8>, String> {
    if let Ok(repo_root) = Root::of(&request.source.root) {
        let mut cargo = CargoMetadata::new();
        request.resolver.cargo_metadata =
            cargo.snapshot_for_roots(&repo_root, &request.scope.roots, &[]);
    }
    archkeel_rust_collector::encoded_reply(request, archkeel_rust_collector::provenance(), version)
}
