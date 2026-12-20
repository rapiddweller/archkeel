// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Operations on a concrete producer. Detection and collection state stay local to it.
use crate::config::Config;
use crate::layouts::DetectedProject;
use crate::observations::{ClaimFailure, Production};
use crate::refusal::Refusal;
use crate::repository::Root;
use archkeel_facts::data::entry_points::EntryPoints;
use archkeel_facts::envelope::{Facts, Reply};
use archkeel_facts::protocol::Version;
use archkeel_facts::request::{Request, Resolver};

#[derive(Clone, Copy)]
pub(crate) struct Scan<'a> {
    pub(crate) root: &'a str,
    pub(crate) exclude_tests: bool,
    pub(crate) code_index: bool,
}

#[derive(Default)]
pub(crate) struct Files {
    pub(super) excluded: Vec<String>,
    pub(super) manifest: Option<String>,
}

pub(crate) struct Registration {
    pub(crate) manifests: &'static [&'static str],
    pub(crate) priority: u8,
    pub(crate) tests: bool,
}

pub(crate) trait Producer {
    type Detection;
    type Prepared;
    const MANIFESTS: &'static [&'static str] = &[];
    const PRIORITY: u8 = 255;
    fn entry_points(
        _: &Root,
        _: Option<&str>,
        _: &[(&str, &str)],
        _: Option<&Resolver>,
    ) -> Option<EntryPoints> {
        None
    }
    const TESTS: bool = false;
    const FEATURES: &'static [&'static str] = &[];
    // Admission permissions for specific evidence, independent of rule capabilities.
    const ROUTES: bool = false;
    const HTTP_GETS: bool = false;
    const WRITTEN_TARGETS: bool = false;
    fn permissions() -> Permissions {
        Permissions {
            routes: Self::ROUTES,
            http_gets: Self::HTTP_GETS,
            written_targets: Self::WRITTEN_TARGETS,
        }
    }
    fn registration() -> Registration {
        Registration {
            manifests: Self::MANIFESTS,
            priority: Self::PRIORITY,
            tests: Self::TESTS,
        }
    }
    fn detect(
        _: &Root,
        _: &mut Self::Detection,
        _: &str,
        _: &str,
        _: bool,
    ) -> Result<Option<DetectedProject>, Refusal> {
        Ok(None)
    }
    fn configure(config: &Config) -> Resolver;
    fn version(config: &Config) -> Version {
        if config.exclude_test_sources {
            Version::V18
        } else {
            Version::V17
        }
    }
    fn collect(inputs: Self::Prepared, request: Request, explorer: bool) -> Production;
    fn check(facts: &Facts, scanned: Option<Scan<'_>>) -> Result<(), ClaimFailure>;
    fn bind(root: &Root, reply: &Reply) -> Result<(), Refusal>;
    fn is_test(_: &str) -> bool {
        false
    }
    fn code_index(_: &mut Resolver, _: Vec<String>) {}
}

pub(crate) struct Permissions {
    pub(super) routes: bool,
    pub(super) http_gets: bool,
    pub(super) written_targets: bool,
}
