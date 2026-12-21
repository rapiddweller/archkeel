// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Java uses explicit roots and binds the live source listing.
use super::interface::{Files, Producer, Scan};
use crate::config::Config;
use crate::observations::{no_navigation, ClaimFailure, Observations, Production};
use crate::refusal::{refused, Refusal};
use crate::repository::Root;
use archkeel_facts::envelope::{CollectionState, Facts, Reply};
use archkeel_facts::request::{JavaSettings, Request, Resolver};

pub(crate) struct Java;

impl Producer for Java {
    const EVIDENCE: &'static [super::interface::Evidence] = &[
        super::interface::Evidence::Inventory,
        super::interface::Evidence::ModuleImports,
    ];
    type Prepared = Files;
    fn configure(_: &Config) -> Resolver {
        Resolver::Java(JavaSettings {})
    }

    fn collect(inputs: Self::Prepared, request: Request, explorer: bool) -> Production {
        let request = request.java()?;
        let candidates = crate::git::project_files(
            std::path::Path::new(&request.source.root),
            &["**/*.java".into()],
        )
        .map_err(|why| why.to_string())?;
        let reply = archkeel_java_collector::typed_reply(request, candidates, &inputs.excluded)?;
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
