// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Kotlin detects the standard Maven and Gradle layout and binds the live source listing.
use super::interface::{DetectedProject, DetectionInput, Files, Producer, Registration, Scan};
use super::jvm_layout;
use super::project_files::ProjectTree;
use crate::config::Config;
use crate::observations::{no_navigation, ClaimFailure, Observations, Production};
use crate::refusal::Refusal;
use archkeel_facts::envelope::{CollectionState, Facts};
use archkeel_facts::language::Language;
use archkeel_facts::request::{KotlinSettings, Request, Resolver};

pub(crate) struct Kotlin;

impl Producer for Kotlin {
    const REGISTRATION: Registration = Registration {
        manifests: jvm_layout::MANIFESTS,
        priority: 5,
        ..Registration::EXPLICIT_ROOTS
    };
    type Detection = ();

    fn detect(
        fs: &mut ProjectTree<'_>,
        _: &mut Self::Detection,
        input: DetectionInput<'_>,
    ) -> Result<Option<DetectedProject>, Refusal> {
        jvm_layout::detect(fs, input, Language::Kotlin, ".kt")
    }

    type Prepared = Files;
    fn configure(_: &Config) -> Resolver {
        Resolver::Kotlin(KotlinSettings { code_index: false })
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
