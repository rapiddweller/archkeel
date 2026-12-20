// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! TypeScript selects the collection mode from the manifest and requested inventory.
use super::interface::{Producer, Scan};
use crate::config::Config;
use crate::config::{flag, invalid, posix, safe_path, Refused};
use crate::entry_points::Reader;
use crate::layouts::DetectedProject;
use crate::observations::{no_navigation, ClaimFailure, Observations, Production};
use crate::refusal::{refused, Refusal};
use crate::repository::Root;
use archkeel_facts::envelope::{CollectionState, Facts, Profile, Reply};
use archkeel_facts::protocol::reply_version;
use archkeel_facts::request::{Request, Resolver, TypeScriptSettings};
use toml::Table;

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
    type Detection = ();
    type Prepared = Prepared;
    const MANIFESTS: &'static [&'static str] = &["tsconfig.json"];
    const PRIORITY: u8 = 1;
    const HTTP_GETS: bool = true;
    const FEATURES: &'static [&'static str] = archkeel_typescript_collector::TEST_FEATURES;
    const ENTRIES: Option<Reader> = Some(Reader::PackageManifests);
    const TESTS: bool = true;

    fn detect(
        root: &Root,
        _: &mut Self::Detection,
        dir: &str,
        path: &str,
        _: bool,
    ) -> Result<Option<DetectedProject>, Refusal> {
        crate::layouts::detect_typescript(root, dir, path)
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

    fn code_index(resolver: &mut Resolver, sources: Vec<String>) {
        if let Resolver::TypeScript(settings) = resolver {
            settings.test_sources = Some(sources);
        }
    }
}

pub(crate) fn project_file(scan: &Table, profile: Profile) -> Result<String, Refused> {
    match scan.get("tsconfig") {
        None => Ok("tsconfig.json".to_owned()),
        Some(_) if profile != Profile::TypeScript => Err(invalid(
            "scan.tsconfig is only valid when scan.language is typescript",
        )),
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
pub(super) fn prepare(config: &Config, listing: Option<String>, automatic: bool) -> Prepared {
    let mode = match listing {
        Some(paths) => ModeState::Index(paths),
        None if config.typescript_declarations => ModeState::Exports,
        None => ModeState::Verification,
    };
    Prepared { mode, automatic }
}
