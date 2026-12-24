// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Report scan phase times on the timing channel.

use std::io::{self, Write};
use std::time::Duration;

use archkeel_runner::{PhaseClock, Scanned};
use serde::Serialize;
use serde_json::{json, Value};

use crate::rules::RuleTimes;

// The wall-clock seconds of the phases of one scan (#659, AD-878): `prepare` (configuration, Git
// state, survey, inside contracts, provenance documents and compiler preparation), `collect` (the linked collector),
// `validate` (admission validates the reply once), `evaluate` (rules, topology, explaining rows)
// and `render` (the document, any requested page, and the final JSON encoding). A system run
// adds `join`: the part documents become one frame with the system page. The collector hands its
// typed reply to the core in the same process (AD-406), so there is no encode or decode step. When
// the scan request sets `timings`, the core writes exactly one JSON line to standard error: the
// seconds, or `refused` for a scan that was refused in whole or in a part. The frame does not
// change. The phases of the parts of a system run are summed.
/// The protocol word of the timings line.
const PROTOCOL: &str = "archkeel-core-timings-1";

/// The time of each phase of one scan, or of the sum of the parts of a system run.
#[derive(Clone, Copy, Default)]
pub(crate) struct Phases {
    pub(crate) prepare: Duration,
    /// Repository, contract, and file-size preparation time inside `prepare`.
    pub(crate) prepare_repo: Duration,
    /// Compiler-facts / producer preparation time inside `prepare`.
    pub(crate) prepare_producer: Duration,
    pub(crate) collect: Duration,
    pub(crate) validate: Duration,
    pub(crate) evaluate: Duration,
    pub(crate) render: Duration,
    pub(crate) model_derivation: Duration,
    pub(crate) eval_rules: Duration,
    pub(crate) report_ruling: Duration,
    /// The join of the frames of the parts of a system run; zero for one configuration.
    pub(crate) join: Duration,
    /// The time from the read request to the end of the frame in the core, not the time of the CLI:
    /// the phases and the rest that no phase measures.
    pub(crate) wall: Duration,
}

impl Phases {
    /// Return `(repository, producer)` preparation times matching `self.prepare`.
    pub(crate) fn prepare_breakdown(&self) -> (Duration, Duration) {
        if self.prepare_repo.saturating_add(self.prepare_producer) == self.prepare {
            (self.prepare_repo, self.prepare_producer)
        } else {
            (self.prepare, Duration::ZERO)
        }
    }
    /// The evaluation and rendering phases between the supplied monotonic times.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "exercised directly by phase timing unit tests")
    )]
    pub(crate) fn evaluation(
        start: Option<Duration>,
        render: Option<Duration>,
        end: Option<Duration>,
    ) -> Phases {
        Phases {
            evaluate: render
                .zip(start)
                .map_or(Duration::ZERO, |(end, start)| end.saturating_sub(start)),
            render: end
                .zip(render)
                .map_or(Duration::ZERO, |(end, start)| end.saturating_sub(start)),
            ..Phases::default()
        }
    }

    /// Evaluation and join phases between `start` and `render`.
    ///
    /// `join` ran strictly inside `[start, render]`, so subtracting it from `evaluate` preserves
    /// disjoint phase boundaries and avoids double counting.
    pub(crate) fn evaluated_with_join(
        start: Option<Duration>,
        render: Option<Duration>,
        join: Duration,
    ) -> Phases {
        let total = render
            .zip(start)
            .map_or(Duration::ZERO, |(end, start)| end.saturating_sub(start));
        Phases {
            evaluate: total.saturating_sub(join),
            join,
            ..Phases::default()
        }
    }

    /// Add the times of the model derivation, the rule evaluation and the ruling.
    pub(crate) fn with_stages(self, model_derivation: Duration, rules: RuleTimes) -> Phases {
        Phases {
            model_derivation,
            eval_rules: rules.eval,
            report_ruling: rules.report,
            ..self
        }
    }

    /// The timings line: the phases in the order of the run, in seconds.
    pub(crate) fn line(&self) -> String {
        let seconds = |time: Duration| format!("{:.6}", time.as_secs_f64());
        let (repo_prepare, producer_prepare) = self.prepare_breakdown();
        format!(
            "{{\"protocol\":\"{PROTOCOL}\",\"clock\":\"monotonic\",\"unit\":\"seconds\",\
\"phases\":{{\"prepare\":{},\"collect\":{},\"validate\":{},\"evaluate\":{},\"render\":{},\"join\":{}}},\
\"prepare_breakdown\":{{\"repository\":{},\"producer\":{}}},\
\"core_seconds\":{}}}",
            seconds(self.prepare),
            seconds(self.collect),
            seconds(self.validate),
            seconds(self.evaluate),
            seconds(self.render),
            seconds(self.join),
            seconds(repo_prepare),
            seconds(producer_prepare),
            seconds(self.wall),
        )
    }

    /// The timings line of a scan that was refused in whole or in a part: no seconds.
    pub(crate) fn refused_line() -> String {
        format!("{{\"protocol\":\"{PROTOCOL}\",\"refused\":true}}")
    }
}

const STORE_PROTOCOL: &str = "archkeel-core-store-timings-1";

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StoreLayer {
    /// The `check-identity` request: it measures the inputs and probes both layers.
    Identity,
    BaseVerification,
    BaseDiscovery,
    Code,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StorePhase {
    CheckIdentity,
    IdentityAndProbeHit,
    IdentityAndProbeMiss,
    VerificationFrame,
    VerificationBreakdown,
    DiscoveryFrame,
    RecheckInputs,
    PrepareBaseProjection,
    ProjectStoreRows,
    PrepareStoreMetadata,
    PublishStore,
    ProbeHit,
    ProbeMiss,
    PrepareAndCollect,
    PartCollection,
    ProjectExplorer,
    BodyDigests,
    ReadBaseIndex,
    PublishStoreWithInputRecheck,
    CodePublicationBreakdown,
}

#[derive(Serialize)]
struct StoreWallSample {
    protocol: &'static str,
    layer: StoreLayer,
    phase: StorePhase,
    wall_seconds: f64,
}

/// Write opt-in store timing diagnostics to stderr. Keep the receipt on stdout.
pub(crate) struct StoreTiming<'a> {
    clock: Option<&'a PhaseClock>,
    started: Option<Duration>,
    layer: StoreLayer,
}

impl<'a> StoreTiming<'a> {
    pub(crate) fn new(clock: Option<&'a PhaseClock>, layer: StoreLayer) -> Self {
        Self {
            clock,
            started: clock.map(PhaseClock::now),
            layer,
        }
    }

    fn sample(&mut self, phase: StorePhase) -> Option<StoreWallSample> {
        let clock = self.clock?;
        let started = self.started?;
        let finished = clock.now();
        self.started = Some(finished);
        Some(StoreWallSample {
            protocol: STORE_PROTOCOL,
            layer: self.layer,
            phase,
            wall_seconds: finished.saturating_sub(started).as_secs_f64(),
        })
    }

    pub(crate) fn record(&mut self, phase: StorePhase) {
        if let Some(sample) = self.sample(phase) {
            emit(json!(sample));
        }
    }

    /// The start of the input recheck, which lies inside the interval `publish_store_with_input_recheck`.
    pub(crate) fn begin_input_recheck(&self) -> Option<Duration> {
        self.clock.map(PhaseClock::peek)
    }

    /// Report the input recheck as a breakdown. Do not add it to the layer intervals.
    pub(crate) fn input_rechecked(&self, started: Option<Duration>) {
        if self.clock.is_some() {
            let input_recheck = PhaseClock::peek_elapsed(self.clock, started);
            emit(json!({
                "protocol": STORE_PROTOCOL,
                "layer": self.layer,
                "phase": StorePhase::CodePublicationBreakdown,
                "input_recheck_seconds": input_recheck.as_secs_f64(),
            }));
        }
    }

    pub(crate) fn part(&self, part: Option<&str>, scanned: &Scanned) {
        if self.clock.is_some() {
            emit(json!({
                "protocol": STORE_PROTOCOL,
                "layer": self.layer,
                "phase": StorePhase::PartCollection,
                "part": part,
                "prepare_seconds": scanned.prepared.as_secs_f64(),
                "producer_prepare_seconds": scanned.producer_prepared.as_secs_f64(),
                "collect_seconds": scanned.collected.as_secs_f64(),
                "validate_seconds": scanned.validated.as_secs_f64(),
            }));
        }
    }

    pub(crate) fn evaluation(&self, phases: &Phases) {
        if self.clock.is_some() {
            let (repository, producer) = phases.prepare_breakdown();
            emit(json!({
                "protocol": STORE_PROTOCOL,
                "layer": self.layer,
                "phase": StorePhase::VerificationBreakdown,
                "repository_prepare_seconds": repository.as_secs_f64(),
                "producer_prepare_seconds": producer.as_secs_f64(),
                "collect_seconds": phases.collect.as_secs_f64(),
                "validate_seconds": phases.validate.as_secs_f64(),
                "evaluate_seconds": phases.evaluate.as_secs_f64(),
                "join_seconds": phases.join.as_secs_f64(),
                "render_seconds": phases.render.as_secs_f64(),
                "model_derivation_seconds": phases.model_derivation.as_secs_f64(),
                "eval_rules_seconds": phases.eval_rules.as_secs_f64(),
                "report_ruling_seconds": phases.report_ruling.as_secs_f64(),
            }));
        }
    }
}

fn emit(diagnostic: Value) {
    // Diagnostic output must never change the outcome of publication.
    let _ = writeln!(io::stderr().lock(), "{diagnostic}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_store_timing_has_no_sample() {
        let mut timing = StoreTiming::new(None, StoreLayer::Code);
        assert!(timing.sample(StorePhase::ProbeHit).is_none());
    }

    #[test]
    fn store_timing_samples_are_named_disjoint_intervals() {
        let clock = PhaseClock::stepping();
        let mut timing = StoreTiming::new(Some(&clock), StoreLayer::BaseVerification);
        clock.now();
        let first = json!(timing.sample(StorePhase::IdentityAndProbeMiss).unwrap());
        assert_eq!(
            first,
            json!({
                "protocol": "archkeel-core-store-timings-1",
                "layer": "base_verification",
                "phase": "identity_and_probe_miss",
                "wall_seconds": 0.002,
            })
        );
        let second = json!(timing.sample(StorePhase::VerificationFrame).unwrap());
        assert_eq!(second["phase"], "verification_frame");
        assert_eq!(second["wall_seconds"], 0.001);
    }

    #[test]
    fn the_identity_check_is_one_named_interval() {
        let clock = PhaseClock::stepping();
        let mut timing = StoreTiming::new(Some(&clock), StoreLayer::Identity);
        let sample = json!(timing.sample(StorePhase::CheckIdentity).unwrap());
        assert_eq!(sample["layer"], "identity");
        assert_eq!(sample["phase"], "check_identity");
        assert_eq!(sample["wall_seconds"], 0.001);
    }
}
