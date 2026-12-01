// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The count of progress points of a run (AD-2380). A progress point is the start or the end of a
//! collector or of a phase, or output of the compiler-facts build. The core reads the count to
//! tell the shell that the run moves.

use std::sync::atomic::{AtomicU64, Ordering};

static STEPS: AtomicU64 = AtomicU64::new(0);

/// Record one progress point.
pub(crate) fn step() {
    STEPS.fetch_add(1, Ordering::Relaxed);
}

/// The number of progress points so far.
pub fn steps() -> u64 {
    STEPS.load(Ordering::Relaxed)
}
