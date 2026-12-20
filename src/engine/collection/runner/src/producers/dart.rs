// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Dart uses a package manifest and binds the live source listing.
use super::interface::{Producer, Scan};
use crate::config::Config;
use crate::layouts::DetectedProject;
use crate::observations::ClaimFailure;
use crate::observations::{no_navigation, Observations, Production};
use crate::refusal::{refused, Refusal};
use crate::repository::Root;
use archkeel_facts::envelope::{CollectionState, Facts, Reply};
use archkeel_facts::protocol::reply_version;
use archkeel_facts::request::{DartSettings, Request, Resolver};

pub(crate) struct Dart;

impl Producer for Dart {
    type Detection = ();
    type Prepared = ();
    const MANIFESTS: &'static [&'static str] = &["pubspec.yaml"];

    const PRIORITY: u8 = 2;
    const FEATURES: &'static [&'static str] = archkeel_dart_collector::TEST_FEATURES;
    fn detect(
        root: &Root,
        _: &mut Self::Detection,
        dir: &str,
        path: &str,
        _: bool,
    ) -> Result<Option<DetectedProject>, Refusal> {
        crate::layouts::detect_dart(root, dir, path)
    }
    fn configure(_: &Config) -> Resolver {
        Resolver::Dart(DartSettings {})
    }

    fn collect(_: Self::Prepared, request: Request, explorer: bool) -> Production {
        let version = reply_version(request.protocol_version);
        let reply = archkeel_dart_collector::typed_reply(
            &request.dart()?,
            archkeel_dart_collector::provenance(),
            version,
            explorer,
        )?;
        Ok(Observations::new(
            reply,
            CollectionState::Complete,
            no_navigation(explorer),
        ))
    }

    fn check(facts: &Facts, _: Option<Scan<'_>>) -> Result<(), ClaimFailure> {
        archkeel_dart_collector::check(facts).map_err(|reason| ClaimFailure::Producer {
            profile: facts.profile,
            reason,
        })
    }

    fn bind(root: &Root, reply: &Reply) -> Result<(), Refusal> {
        crate::input_binding::bound(root, reply).map_err(|why| refused("collector", why))
    }
}
