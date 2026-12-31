// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Kotlin detects the standard Maven and Gradle layout and binds the live source listing.
use super::interface::{
    DetectedProject, Detection, DetectionInput, DirManifest, Files, Producer, Registration, Scan,
};
use super::jvm_layout;
use super::project_files::ProjectTree;
use crate::config::Config;
use crate::observations::{no_navigation, ClaimFailure, Observations, Production};
use crate::refusal::Refusal;
use archkeel_facts::envelope::{CollectionState, Facts};
use archkeel_facts::request::{KotlinSettings, Request, Resolver};

pub(crate) struct Kotlin;

impl Producer for Kotlin {
    const REGISTRATION: Registration = Registration {
        manifests: jvm_layout::MANIFESTS,
        dir_manifest: Some(DirManifest::JvmModule),
        priority: 5,
        reads_inventory: true,
        ..Registration::EXPLICIT_ROOTS
    };

    fn detect(
        fs: &mut ProjectTree<'_>,
        _: &mut Detection,
        input: DetectionInput<'_>,
    ) -> Result<Option<DetectedProject>, Refusal> {
        jvm_layout::detect::<KotlinSettings>(fs, input)
    }

    type Prepared = Files;
    fn configure(_: &Config) -> Resolver {
        Resolver::syntax::<KotlinSettings>()
    }

    fn collect(inputs: Self::Prepared, request: Request, explorer: bool) -> Production {
        let request = request.syntax::<KotlinSettings>()?;
        let candidates =
            jvm_layout::candidates(&request.source.root).map_err(|why| why.to_string())?;
        let reply = archkeel_kotlin_collector::typed_reply(
            request,
            candidates,
            &inputs.excluded,
            super::java::inventory_of(&inputs.scope),
        )?;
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
