// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_peek_is_not_a_phase_boundary() {
    let clock = PhaseClock::stepping();
    assert_eq!(clock.now(), Duration::from_millis(1));
    let started = Some(clock.peek());
    assert_eq!(clock.peek(), Duration::from_millis(1));
    assert_eq!(
        PhaseClock::peek_elapsed(Some(&clock), started),
        Duration::ZERO
    );
    assert_eq!(clock.stepping_reads(), Some(1));
}

#[test]
fn a_peek_stage_without_a_clock_is_zero() {
    assert_eq!(PhaseClock::peek_elapsed(None, None), Duration::ZERO);
    let clock = PhaseClock::monotonic();
    assert_eq!(PhaseClock::peek_elapsed(Some(&clock), None), Duration::ZERO);
}
