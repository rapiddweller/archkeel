// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Kotlin uses explicit roots and binds the live source listing.
use super::interface::{CallerSearch, Files, Producer, Registration, Scan};
use crate::config::Config;
use crate::observations::{no_navigation, ClaimFailure, Observations, Production};
use archkeel_facts::envelope::{CollectionState, Facts};
use archkeel_facts::request::{KotlinSettings, Request, Resolver};

pub(crate) struct Kotlin;

impl Producer for Kotlin {
    type Detection = ();
    type Prepared = Files;
    const REGISTRATION: Registration = Registration {
        callers: Some(CallerSearch::Kotlin),
        ..Registration::EXPLICIT_ROOTS
    };
    fn configure(_: &Config) -> Resolver {
        Resolver::Kotlin(KotlinSettings {})
    }

    fn collect(inputs: Self::Prepared, request: Request, explorer: bool) -> Production {
        let request = request.kotlin()?;
        let candidates = super::project_files::syntax_candidates(&request)?;
        let reply = archkeel_kotlin_collector::typed_reply(request, candidates, &inputs.excluded)?;
        Ok(Observations::new(
            reply,
            CollectionState::Unsupported,
            no_navigation(explorer),
        ))
    }

    fn check(_: &Facts, _: Option<Scan<'_>>) -> Result<(), ClaimFailure> {
        Ok(())
    }
}
