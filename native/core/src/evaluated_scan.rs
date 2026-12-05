// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The evaluated scan before it is published alone or joined into a system.

use std::time::Duration;

use serde::Serialize;

use super::collection_frame::{Verification, VerificationBinding};
use super::{Answered, Parts, Phases};

#[derive(Serialize)]
struct Publication<'a> {
    #[serde(flatten)]
    parts: &'a Parts,
    #[serde(flatten)]
    binding: Option<VerificationBinding<'a>>,
}

#[cfg(any(test, feature = "harness"))]
pub(crate) fn run(
    run: super::Run<
        impl FnOnce(Option<&archkeel_store::Ingested>, super::Shared) -> Option<String>,
        impl FnOnce(String, Option<&archkeel_store::Ingested>) -> super::Trust,
    >,
    clock: Option<&impl Fn() -> Duration>,
) -> Result<Answered, String> {
    super::evaluate(run, clock)?.publish(clock, false)
}

pub(crate) struct EvaluatedScan {
    pub(super) ruling: archkeel_report::Ruling,
    pub(super) parts: Parts,
    pub(super) verification: Verification,
    pub(super) system_names: Option<SystemNames>,
    pub(super) case: String,
    pub(super) html: bool,
    pub(crate) names_a_gap: bool,
    pub(crate) timings: Phases,
}

pub(super) struct SystemNames {
    pub(super) components: Vec<String>,
    pub(super) modules: Vec<String>,
}

impl SystemNames {
    pub(super) fn of(engine: &crate::engine::Engine) -> Self {
        Self {
            components: engine
                .usable()
                .into_iter()
                .flat_map(crate::contract::Usable::collection_intent)
                .flat_map(|contract| contract.components())
                .map(|component| component.id().as_text().to_owned())
                .collect(),
            modules: engine
                .graph()
                .into_iter()
                .flat_map(archkeel_model::Graph::module_rows)
                .map(|(_, module)| module.name().to_owned())
                .collect(),
        }
    }
}

impl EvaluatedScan {
    pub(crate) fn publish(
        self,
        clock: Option<&impl Fn() -> Duration>,
        bind_verification: bool,
    ) -> Result<Answered, String> {
        let started = clock.map(|now| now());
        let publication = Publication {
            parts: &self.parts,
            binding: bind_verification.then(|| self.verification.binding()),
        };
        let (frame, html) = self
            .ruling
            .with_html(self.html)
            .frame(&publication)
            .map_err(|error| format!("{}: an inconsistent frame: {error}", self.case))?
            .into_parts();
        let mut timings = self.timings;
        if let Some((now, start)) = clock.zip(started) {
            timings.render += now().saturating_sub(start);
        }
        Ok(Answered {
            frame,
            html,
            names_a_gap: self.names_a_gap,
            timings: Some(timings),
            timings_asked: false,
        })
    }
}
