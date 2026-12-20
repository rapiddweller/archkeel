// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! TypeScript selects the collection mode from the manifest and requested inventory.
use super::*;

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
    const MANIFESTS: &'static [&'static str] = &["tsconfig.json"];
    const PRIORITY: u8 = 1;
    const HTTP_GETS: bool = true;
    const FEATURES: &'static [&'static str] = archkeel_typescript_collector::TEST_FEATURES;
    const ENTRIES: Option<Reader> = Some(Reader::PackageManifests);
    const TESTS: bool = true;

    fn detect(
        root: &Root,
        _: &mut CargoMetadata,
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

    fn collect(inputs: Ready, request: Request, explorer: bool) -> Production {
        let version = reply_version(request.protocol_version);
        let request = request.typescript()?;
        let (mode, inventory) = inputs.typescript.inputs(inputs.manifest.is_some());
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

    fn check(_: &Facts, _: Option<(&str, bool, bool)>) -> Result<(), String> {
        Ok(())
    }

    fn bind(_: &Root, _: &Reply) -> Result<(), String> {
        Ok(())
    }

    fn is_test(file: &str) -> bool {
        archkeel_typescript_collector::is_test_source(file)
    }

    fn keep_listing(plan: &mut Plan, listing: String) {
        plan.typescript = ModeState::Index(listing);
    }

    fn code_index(resolver: &mut Resolver, sources: Vec<String>) {
        if let Resolver::TypeScript(settings) = resolver {
            settings.test_sources = Some(sources);
        }
    }
}
