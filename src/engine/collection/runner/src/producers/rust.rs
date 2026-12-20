// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Rust prepares Cargo inputs and checks claims against scan settings.
use super::interface::{Producer, Scan};
use crate::cargo_metadata::CargoMetadata;
use crate::config::Config;
use crate::entry_points::Reader;
use crate::layouts::DetectedProject;
use crate::observations::{ClaimFailure, Production};
use crate::refusal::Refusal;
use crate::repository::Root;
use crate::rustc_facts_preparation::{RustInputs, RustPlan};
use archkeel_facts::envelope::{Facts, Reply};
use archkeel_facts::request::{Request, Resolver, RustSettings};
pub(super) type Planning = RustPlan;

pub(crate) struct Rust;

impl Producer for Rust {
    type Detection = CargoMetadata;
    type Prepared = RustInputs;
    const MANIFESTS: &'static [&'static str] = &["Cargo.toml"];
    const PRIORITY: u8 = 0;
    const WRITTEN_TARGETS: bool = true;
    const FEATURES: &'static [&'static str] = archkeel_rust_collector::TEST_FEATURES;
    const ENTRIES: Option<Reader> = Some(Reader::CargoTargets);

    fn detect(
        root: &Root,
        cargo: &mut Self::Detection,
        dir: &str,
        path: &str,
        _: bool,
    ) -> Result<Option<DetectedProject>, Refusal> {
        crate::layouts::detect_rust(root, cargo, Some(root.path()), dir, path)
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

    fn code_index(resolver: &mut Resolver, _: Vec<String>) {
        if let Resolver::Rust(settings) = resolver {
            settings.code_index = true;
        }
    }
}
