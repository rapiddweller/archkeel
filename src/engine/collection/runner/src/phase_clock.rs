// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read the monotonic clock for Core and Runner phase timings.

use std::cell::OnceCell;
use std::time::{Duration, Instant};

#[cfg(any(test, feature = "test-phase-clock"))]
use std::cell::Cell;

/// The elapsed time from the first measurement of a run.
pub struct PhaseClock {
    origin: OnceCell<Instant>,
    #[cfg(any(test, feature = "test-phase-clock"))]
    ticks: Option<Cell<u64>>,
}

impl PhaseClock {
    /// Create a clock without reading it.
    pub const fn monotonic() -> Self {
        Self {
            origin: OnceCell::new(),
            #[cfg(any(test, feature = "test-phase-clock"))]
            ticks: None,
        }
    }

    /// Read the time relative to the first measurement.
    pub fn now(&self) -> Duration {
        #[cfg(any(test, feature = "test-phase-clock"))]
        if let Some(ticks) = &self.ticks {
            let next = ticks.get().saturating_add(1);
            ticks.set(next);
            return Duration::from_millis(next);
        }
        self.origin.get_or_init(Instant::now).elapsed()
    }

    /// Measure from a start time. Read the clock only when both inputs are present.
    pub fn elapsed(clock: Option<&Self>, start: Option<Duration>) -> Duration {
        clock.zip(start).map_or(Duration::ZERO, |(clock, start)| {
            clock.now().saturating_sub(start)
        })
    }

    /// Read the time like `now`, but never as a phase boundary: a stepping clock does not advance.
    /// A stage that lies inside a phase uses it, so the phase tick counts stay those of the phases.
    pub fn peek(&self) -> Duration {
        #[cfg(any(test, feature = "test-phase-clock"))]
        if let Some(ticks) = &self.ticks {
            return Duration::from_millis(ticks.get());
        }
        self.origin.get_or_init(Instant::now).elapsed()
    }

    /// Measure a stage from a `peek` start time. Read the clock only when both inputs are present.
    pub fn peek_elapsed(clock: Option<&Self>, start: Option<Duration>) -> Duration {
        clock.zip(start).map_or(Duration::ZERO, |(clock, start)| {
            clock.peek().saturating_sub(start)
        })
    }

    /// Create a test clock that advances by one millisecond on each read.
    #[cfg(any(test, feature = "test-phase-clock"))]
    pub const fn stepping() -> Self {
        Self {
            origin: OnceCell::new(),
            ticks: Some(Cell::new(0)),
        }
    }

    /// Return the number of reads when this is a stepping clock.
    #[cfg(any(test, feature = "test-phase-clock"))]
    pub fn stepping_reads(&self) -> Option<u64> {
        self.ticks.as_ref().map(Cell::get)
    }
}

#[cfg(test)]
#[path = "../tests/unit/phase_clock_tests.rs"]
mod tests;
