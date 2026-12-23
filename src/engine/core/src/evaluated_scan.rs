// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The evaluated scan before it is published alone or joined into a system.

use std::collections::BTreeMap;

use archkeel_runner::PhaseClock;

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
pub(crate) fn run(run: super::Run, clock: Option<&PhaseClock>) -> Result<Answered, String> {
    super::evaluate(run, clock)?.publish(clock, false)
}

pub(crate) struct EvaluatedScan {
    pub(super) ruling: archkeel_report::Ruling,
    pub(super) parts: Parts,
    pub(super) verification: Verification,
    pub(super) case: String,
    pub(crate) names_a_gap: bool,
    pub(crate) timings: Phases,
}

impl EvaluatedScan {
    /// The store projects these records from their types, so the frame does not carry the explorer.
    pub(crate) fn take_records(
        &mut self,
    ) -> (
        Vec<archkeel_report::ExplorerPart>,
        BTreeMap<String, archkeel_report::Location>,
    ) {
        (
            std::mem::take(&mut self.parts.explorer),
            self.parts.locations.clone(),
        )
    }

    pub(crate) fn into_ruling_and_frame(
        self,
        clock: Option<&PhaseClock>,
        bind_verification: bool,
    ) -> Result<
        (
            archkeel_report::Ruling,
            archkeel_report::EngineFrame,
            bool,
            Phases,
        ),
        String,
    > {
        let started = clock.map(PhaseClock::now);
        let publication = Publication {
            parts: &self.parts,
            binding: bind_verification.then(|| self.verification.binding()),
        };
        let frame = self
            .ruling
            .frame(&publication)
            .map_err(|error| format!("{}: an inconsistent frame: {error}", self.case))?;
        let mut timings = self.timings;
        timings.render += PhaseClock::elapsed(clock, started);
        Ok((self.ruling, frame, self.names_a_gap, timings))
    }

    pub(crate) fn publish(
        self,
        clock: Option<&PhaseClock>,
        bind_verification: bool,
    ) -> Result<Answered, String> {
        let (_ruling, frame, names_a_gap, timings) =
            self.into_ruling_and_frame(clock, bind_verification)?;
        Ok(Answered {
            frame: super::Frame::Document(frame.into_document()),
            names_a_gap,
            timings: Some(timings),
            timings_asked: false,
        })
    }
}
