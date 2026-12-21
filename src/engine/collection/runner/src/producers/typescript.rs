// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! TypeScript selects the collection mode from the manifest and requested inventory.
use super::declared::DeclaredLanguage;
use super::interface::{CodeIndex, DetectedProject, DetectionInput, ProjectFiles};
use super::interface::{Producer, Scan, ScannedFile};
use super::project_files::{dir_or_dot, fallback_namespace, join_rel, sanitize_identifier};
use crate::config::Config;
use crate::config::{flag, invalid, posix, safe_path, Refused};
use crate::config_scope::DeclaredScan;
use crate::entry_points::{declared, scope, MAX_MANIFEST_BYTES};
use crate::observations::{no_navigation, ClaimFailure, Observations, Production};
use crate::refusal::{refused, Refusal};
use crate::repository::Root;
use archkeel_facts::data::entry_points::{EntryKind, EntryPoints};
use archkeel_facts::envelope::{CollectionState, Facts, Profile, Reply};
use archkeel_facts::protocol::reply_version;
use archkeel_facts::request::{Request, Resolver, TypeScriptSettings};
use serde_json::Value;
use std::collections::BTreeSet;
use toml::Table;

/// The most manifests that the scan reads in one tree.
const MAX_MANIFESTS: usize = 500;

#[derive(Default)]
pub(crate) enum ModeState {
    #[default]
    Verification,
    Exports,
    Index(String),
}

impl ModeState {
    pub(crate) fn inputs(
        &self,
        automatic: bool,
    ) -> (archkeel_typescript_collector::Mode, Option<&str>) {
        use archkeel_typescript_collector::Mode;

        match self {
            Self::Index(listing) => (Mode::CodeIndex, Some(listing.as_str())),
            Self::Exports => (Mode::Exports, None),
            Self::Verification if automatic => (Mode::Discovery, None),
            Self::Verification => (Mode::Verification, None),
        }
    }
}

pub(crate) struct TypeScript;

impl Producer for TypeScript {
    const EVIDENCE: &'static [super::interface::Evidence] = &[
        super::interface::Evidence::Inventory,
        super::interface::Evidence::ModuleLayout,
        super::interface::Evidence::ModuleImports,
        super::interface::Evidence::DependencyGraph,
        super::interface::Evidence::Signatures,
        super::interface::Evidence::Windows,
        super::interface::Evidence::PublicUses,
        super::interface::Evidence::SymbolPorts,
        super::interface::Evidence::SymbolUml,
    ];
    type Prepared = Prepared;
    const MANIFESTS: &'static [&'static str] = &["tsconfig.json"];
    const PRIORITY: u8 = 1;
    const HTTP_GETS: bool = true;
    const BUILD: super::interface::Build =
        super::interface::Build::linked(archkeel_typescript_collector::TEST_FEATURES);
    const TESTS: bool = true;

    fn entry_points(
        root: &Root,
        manifest: Option<&str>,
        files: &[ScannedFile<'_>],
        _: Option<&Resolver>,
    ) -> Option<EntryPoints> {
        let mut found = EntryPoints::default();
        each_manifest(root, files, scope(manifest), &mut found);
        Some(found)
    }
    fn detect(
        fs: &Root,
        _: &mut super::interface::Detection,
        DetectionInput {
            base_dir,
            manifest: tsconfig,
            ..
        }: DetectionInput<'_>,
    ) -> Result<Option<DetectedProject>, Refusal> {
        let package_name = fs
            .read_file(&join_rel(base_dir, "package.json"))?
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .and_then(|doc| doc.get("name")?.as_str().map(sanitize_identifier));
        let namespace =
            package_name.unwrap_or_else(|| fallback_namespace(fs.root_name(), base_dir));
        // Part ownership separates a conventional src tree from sibling projects.
        // The compiler can still select other files inside the project boundary.
        let src = join_rel(base_dir, "src");
        let owned = if fs.is_dir(&src)? {
            src
        } else {
            dir_or_dot(base_dir)
        };
        Ok(Some(DetectedProject {
            manifest: tsconfig.to_owned(),
            scan: DeclaredScan {
                language: DeclaredLanguage::TypeScriptProject(tsconfig.to_owned()),
                roots: vec![dir_or_dot(base_dir)],
                namespace,
            },
            owned_roots: vec![owned],
        }))
    }

    fn configure(config: &Config) -> Resolver {
        Resolver::TypeScript(TypeScriptSettings {
            test_sources: None,
            tsconfig: config.tsconfig.clone(),
            bundler: config.bundler,
            assembly: config
                .assembly_manifest
                .as_ref()
                .zip(config.assembly_page.as_ref())
                .map(
                    |(manifest, page)| archkeel_facts::request::TypeScriptAssembly {
                        manifest: manifest.clone(),
                        page: page.clone(),
                    },
                ),
        })
    }

    fn collect(inputs: Self::Prepared, request: Request, explorer: bool) -> Production {
        let version = reply_version(request.protocol_version);
        let request = request.typescript()?;
        let (mode, inventory) = inputs.mode.inputs(inputs.automatic);
        let reply = archkeel_typescript_collector::typed_reply(
            &request,
            archkeel_typescript_collector::provenance(),
            version,
            mode,
            inventory,
        )?;
        let navigation = if inventory.is_some() {
            CollectionState::Partial
        } else {
            no_navigation(explorer)
        };
        Ok(Observations::new(
            reply,
            CollectionState::Complete,
            navigation,
        ))
    }

    fn check(_: &Facts, _: Option<Scan<'_>>) -> Result<(), ClaimFailure> {
        Ok(())
    }

    fn bind(_: &Root, _: &Reply) -> Result<(), Refusal> {
        Ok(())
    }

    fn is_test(file: &str) -> bool {
        archkeel_typescript_collector::is_test_source(file)
    }

    fn code_index(resolver: &mut Resolver, sources: Vec<String>, _: CodeIndex) {
        if let Resolver::TypeScript(settings) = resolver {
            settings.test_sources = Some(sources);
        }
    }
}

pub(super) fn inherit_project_file(table: &mut Table, language: &DeclaredLanguage) {
    if let DeclaredLanguage::TypeScriptProject(path) = language {
        table
            .entry("tsconfig")
            .or_insert_with(|| toml::Value::String(path.clone()));
    }
}

pub(crate) fn project_file(scan: &Table, profile: Profile) -> Result<String, Refused> {
    match scan.get("tsconfig") {
        None => Ok("tsconfig.json".to_owned()),
        Some(_) if profile != Profile::TypeScript => Err(super::declared::foreign_project_file()),
        Some(value) => safe_path(value, "scan.tsconfig", false),
    }
}

pub(crate) fn bundler(scan: &Table, profile: Profile) -> Result<bool, Refused> {
    let bundler = flag(scan, "bundler", "scan.bundler must be a boolean")?;
    if scan.contains_key("bundler") && profile != Profile::TypeScript {
        return Err(invalid(
            "scan.bundler is only valid when scan.language is typescript",
        ));
    }
    Ok(bundler)
}

pub(crate) fn assembly_paths(
    scan: &Table,
    profile: Profile,
) -> Result<(Option<String>, Option<String>), Refused> {
    let manifest = scan
        .get("assembly_manifest")
        .map(|value| safe_path(value, "scan.assembly_manifest", false))
        .transpose()?;
    let page = scan
        .get("assembly_page")
        .map(|value| safe_path(value, "scan.assembly_page", false))
        .transpose()?;
    if manifest.is_some() != page.is_some()
        || (manifest.is_some() && profile != Profile::TypeScript)
    {
        return Err(invalid(
            "scan.assembly_manifest and scan.assembly_page require a TypeScript scan",
        ));
    }
    Ok((manifest, page))
}

pub(crate) fn declarations_flag(scan: &Table, profile: Profile) -> Result<bool, Refused> {
    let asked = flag(
        scan,
        "typescript_declarations",
        "scan.typescript_declarations must be a boolean",
    )?;
    if asked && profile != Profile::TypeScript {
        return Err(invalid(
            "scan.typescript_declarations is only valid when scan.language is typescript",
        ));
    }
    Ok(asked)
}

pub(crate) fn check_declared_scope(
    name: &str,
    effective: &Config,
    expected: &Config,
) -> Result<(), Refused> {
    if expected.profile == Profile::TypeScript
        && posix(&effective.tsconfig) != posix(&expected.tsconfig)
    {
        return Err(Refused::Invalid(format!(
            "{name} scan.tsconfig (\"{}\") conflicts with .archkeel.json scan.tsconfig (\"{}\"): \
             the contract owns measurement scope",
            effective.tsconfig, expected.tsconfig
        )));
    }
    Ok(())
}

pub(crate) fn check_inputs(root: &Root, config: &Config) -> Result<(), Refusal> {
    if config.profile == Profile::TypeScript && !root.is_file(&config.tsconfig) {
        return Err(refused(
            "config",
            format!("scan TypeScript config is not a file: {}", config.tsconfig),
        ));
    }
    Ok(())
}

#[derive(Default)]
pub(crate) struct Prepared {
    mode: ModeState,
    automatic: bool,
}
impl super::interface::Prepare for Prepared {
    fn prepare(
        plan: super::interface::Plan,
        _: &Root,
        config: &Config,
        _: &mut Request,
    ) -> Result<Self, Refusal> {
        let listing = plan.listing;
        let automatic = plan.manifest.is_some();
        let mode = match listing {
            Some(paths) => ModeState::Index(paths),
            None if config.typescript_declarations => ModeState::Exports,
            None => ModeState::Verification,
        };
        Ok(Prepared { mode, automatic })
    }
}

/// Stop at the selected project, even when a parent package also declares commands.
fn each_manifest(
    root: &Root,
    files: &[ScannedFile<'_>],
    scope: Option<&str>,
    found: &mut EntryPoints,
) {
    let name = "package.json";
    let mut dirs = BTreeSet::from([scope.unwrap_or_default()]);
    for file in files {
        let mut dir = file.path;
        while let Some((above, _)) = dir.rsplit_once('/') {
            if scope.is_some_and(|base| !archkeel_source::paths::within(base, above)) {
                break;
            }
            dirs.insert(above);
            dir = above;
        }
    }
    let mut manifests = 0;
    for dir in dirs {
        let path = if dir.is_empty() {
            name.to_owned()
        } else {
            format!("{dir}/{name}")
        };
        if !root.is_file(&path) {
            continue;
        }
        manifests += 1;
        if manifests > MAX_MANIFESTS {
            found
                .unread
                .push(format!("{path}: more than {MAX_MANIFESTS} manifests"));
            break;
        }
        match root.read(&path, MAX_MANIFEST_BYTES) {
            Ok(Some((identity, bytes))) => match String::from_utf8(bytes) {
                Ok(text) => {
                    if identity == path {
                        found.manifest_digests.insert(
                            path.clone(),
                            archkeel_facts::identity::sha256_hex(text.as_bytes()),
                        );
                    }
                    package(&path, &text, found);
                }
                Err(_) => found.unread.push(format!("{path}: not UTF-8")),
            },
            Ok(None) => found.unread.push(format!("{path}: cannot be read")),
            Err(_) => found
                .unread
                .push(format!("{path}: more than {MAX_MANIFEST_BYTES} bytes")),
        }
    }
}

/// The command that npm installs for a name: the part after the last `/`, so `@acme/tool` is `tool`.
fn command(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// The `bin` and `main` keys of a `package.json`.
fn package(path: &str, text: &str, found: &mut EntryPoints) {
    let Ok(Value::Object(manifest)) = serde_json::from_str::<Value>(text) else {
        found.unread.push(format!("{path}: cannot be parsed"));
        return;
    };
    let package = manifest.get("name").and_then(Value::as_str);
    match manifest.get("bin") {
        None => {}
        Some(Value::String(file)) => {
            let name = command(package.unwrap_or(file));
            found.entries.push(declared(
                EntryKind::PackageBin,
                name,
                Some(file),
                path,
                "bin".to_owned(),
            ));
        }
        Some(Value::Object(bins)) => {
            for (name, file) in bins {
                match file.as_str() {
                    Some(file) => found.entries.push(declared(
                        EntryKind::PackageBin,
                        command(name),
                        Some(file),
                        path,
                        format!("bin.{name}"),
                    )),
                    None => found
                        .unread
                        .push(format!("{path}: bin.{name} is not a string")),
                }
            }
        }
        Some(_) => found
            .unread
            .push(format!("{path}: bin is not a string or an object")),
    }
    match manifest.get("main") {
        None => {}
        Some(Value::String(file)) => found.entries.push(declared(
            EntryKind::PackageMain,
            package.unwrap_or(file),
            Some(file),
            path,
            "main".to_owned(),
        )),
        Some(_) => found.unread.push(format!("{path}: main is not a string")),
    }
}
