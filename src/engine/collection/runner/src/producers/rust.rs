// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Rust prepares Cargo inputs and checks claims against scan settings.
use super::*;

pub(crate) struct Rust;

impl Producer for Rust {
    const MANIFESTS: &'static [&'static str] = &["Cargo.toml"];
    const PRIORITY: u8 = 0;
    const WRITTEN_TARGETS: bool = true;
    const FEATURES: &'static [&'static str] = archkeel_rust_collector::TEST_FEATURES;
    const ENTRIES: Option<Reader> = Some(Reader::CargoTargets);

    fn detect(
        root: &Root,
        cargo: &mut CargoMetadata,
        dir: &str,
        path: &str,
        _: bool,
    ) -> Result<Option<DetectedProject>, Refusal> {
        crate::layouts::detect_rust(root, cargo, Some(root.path()), dir, path)
    }

    fn plan(_: &Config) -> Plan {
        Plan {
            compiler: Some(RustPlan::new()),
            ..Plan::default()
        }
    }

    fn configure(_: &Config) -> Resolver {
        Resolver::Rust(RustSettings::default())
    }

    fn collect(inputs: Ready, request: Request, explorer: bool) -> Production {
        inputs
            .compiler
            .unwrap_or_default()
            .collect(request, explorer)
    }

    fn check(facts: &Facts, scanned: Option<(&str, bool, bool)>) -> Result<(), String> {
        archkeel_rust_collector::check(facts, scanned)
    }

    fn bind(_: &Root, _: &Reply) -> Result<(), String> {
        Ok(())
    }

    fn code_index(resolver: &mut Resolver, _: Vec<String>) {
        if let Resolver::Rust(settings) = resolver {
            settings.code_index = true;
        }
    }
}
