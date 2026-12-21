// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Kotlin uses explicit roots and binds the live source listing.
use super::interface::{Files, Producer, Scan};
use crate::config::Config;
use crate::observations::{no_navigation, ClaimFailure, Observations, Production};
use crate::refusal::{refused, Refusal};
use crate::repository::Root;
use archkeel_facts::envelope::{CollectionState, Facts, Reply};
use archkeel_facts::request::{KotlinSettings, Request, Resolver};

pub(crate) struct Kotlin;

impl Producer for Kotlin {
    const EVIDENCE: &'static [super::interface::Evidence] =
        &[super::interface::Evidence::Inventory];
    type Prepared = Files;
    fn configure(_: &Config) -> Resolver {
        Resolver::Kotlin(KotlinSettings {})
    }

    fn collect(inputs: Self::Prepared, request: Request, explorer: bool) -> Production {
        let request = request.kotlin()?;
        let candidates = crate::git::project_files(
            std::path::Path::new(&request.source.root),
            &["**/*.kt".into()],
        )
        .map_err(|why| why.to_string())?;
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

    fn bind(root: &Root, reply: &Reply) -> Result<(), Refusal> {
        crate::input_binding::bound(root, reply).map_err(|why| refused("collector", why))
    }
}
