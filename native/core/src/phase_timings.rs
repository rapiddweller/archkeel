// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Report scan phase times on the timing channel.

use std::time::Duration;

// The wall-clock seconds of the phases of one scan (#659, AD-878): `prepare` (configuration, Git
// state, survey, inside contracts, provenance documents and compiler preparation), `collect` (the linked collector),
// `validate` (the store validates the reply once), `evaluate` (rules, topology, explaining rows)
// and `render` (the document, any requested page, and the final JSON encoding). A system run
// adds `join`: the part documents become one frame with the system page. The collector hands its
// typed reply to the core in the same process (AD-406), so there is no encode or decode step. When
// the scan request sets `timings`, the core writes exactly one JSON line to standard error: the
// seconds, or `refused` for a scan that was refused in whole or in a part. The frame does not
// change. The phases of the parts of a system run are summed.
/// The protocol word of the timings line.
const PROTOCOL: &str = "archkeel-core-timings-1";

type PrepareSlot = (std::thread::ThreadId, Option<(Duration, Duration)>);

static LAST_PREPARE_BREAKDOWN: std::sync::Mutex<Vec<PrepareSlot>> =
    std::sync::Mutex::new(Vec::new());

fn set_prepare_breakdown(value: Option<(Duration, Duration)>) {
    let tid = std::thread::current().id();
    let mut guard = match LAST_PREPARE_BREAKDOWN.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    for (owner, slot) in guard.iter_mut() {
        if *owner == tid {
            *slot = value;
            return;
        }
    }
    guard.push((tid, value));
}

fn get_prepare_breakdown() -> Option<(Duration, Duration)> {
    let tid = std::thread::current().id();
    let guard = match LAST_PREPARE_BREAKDOWN.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    for (owner, slot) in guard.iter() {
        if *owner == tid {
            return *slot;
        }
    }
    None
}

/// The time of each phase of one scan, or of the sum of the parts of a system run.
#[derive(Clone, Copy, Default)]
pub(crate) struct Phases {
    pub(crate) prepare: Duration,
    pub(crate) collect: Duration,
    pub(crate) validate: Duration,
    pub(crate) evaluate: Duration,
    pub(crate) render: Duration,
    /// The join of the frames of the parts of a system run; zero for one configuration.
    pub(crate) join: Duration,
    /// The time from the read request to the end of the frame in the core, not the time of the CLI:
    /// the phases and the rest that no phase measures.
    pub(crate) wall: Duration,
}

impl Phases {
    /// Record the split between repository/contract preparation and compiler-facts preparation.
    pub(crate) fn record_prepare_breakdown(repo: Duration, producer: Duration) {
        set_prepare_breakdown(Some((repo, producer)));
    }

    /// Clear any recorded preparation breakdown before a new scan starts on this thread.
    pub(crate) fn clear_prepare_breakdown() {
        set_prepare_breakdown(None);
    }

    /// Return `(repository, producer)` preparation times matching `self.prepare`.
    pub(crate) fn prepare_breakdown(&self) -> (Duration, Duration) {
        match get_prepare_breakdown() {
            Some((repo, producer)) if repo.saturating_add(producer) == self.prepare => {
                (repo, producer)
            }
            _ => (self.prepare, Duration::ZERO),
        }
    }

    /// Return `(repo_prepare, producer_prepare)` from the most recent timed scan on this thread.
    #[cfg(test)]
    pub(crate) fn last_prepare_breakdown() -> (Duration, Duration) {
        get_prepare_breakdown().unwrap_or((Duration::ZERO, Duration::ZERO))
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
