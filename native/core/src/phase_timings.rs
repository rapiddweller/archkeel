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
    /// The evaluation and rendering phases between the supplied monotonic times.
    pub(crate) fn evaluation(
        start: Option<Duration>,
        render: Option<Duration>,
        end: Option<Duration>,
    ) -> Phases {
        Phases {
            evaluate: render
                .zip(start)
                .map_or(Duration::ZERO, |(end, start)| end - start),
            render: end
                .zip(render)
                .map_or(Duration::ZERO, |(end, start)| end - start),
            ..Phases::default()
        }
    }

    /// The sum of two parts of one run.
    pub(crate) fn plus(self, other: Phases) -> Phases {
        Phases {
            prepare: self.prepare + other.prepare,
            collect: self.collect + other.collect,
            validate: self.validate + other.validate,
            evaluate: self.evaluate + other.evaluate,
            render: self.render + other.render,
            join: self.join + other.join,
            wall: self.wall + other.wall,
        }
    }

    /// The timings line: the phases in the order of the run, in seconds.
    pub(crate) fn line(&self) -> String {
        let seconds = |time: Duration| format!("{:.6}", time.as_secs_f64());
        format!(
            "{{\"protocol\":\"{PROTOCOL}\",\"clock\":\"monotonic\",\"unit\":\"seconds\",\
\"phases\":{{\"prepare\":{},\"collect\":{},\"validate\":{},\"evaluate\":{},\"render\":{},\"join\":{}}},\
\"core_seconds\":{}}}",
            seconds(self.prepare),
            seconds(self.collect),
            seconds(self.validate),
            seconds(self.evaluate),
            seconds(self.render),
            seconds(self.join),
            seconds(self.wall),
        )
    }

    /// The timings line of a scan that was refused in whole or in a part: no seconds.
    pub(crate) fn refused_line() -> String {
        format!("{{\"protocol\":\"{PROTOCOL}\",\"refused\":true}}")
    }
}
