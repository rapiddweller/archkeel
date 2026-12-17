// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! What the producers could not state, kept as evidence (AD-4412). No verdict reads it.

use archkeel_facts::envelope::Facts;
use archkeel_facts::limitation::Limitation;

/// The limitations of one reply, or of a joined run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Limitations {
    pub(crate) items: Vec<Limitation>,
    /// True when every producer records limitations. Only then does an empty list prove absence.
    pub(crate) recorded: bool,
}

impl Limitations {
    pub(crate) fn of(facts: &Facts) -> Self {
        Self {
            items: facts.limitations.clone().unwrap_or_default(),
            recorded: facts.limitations.is_some(),
        }
    }

    pub(crate) fn join(&mut self, other: &Self) {
        self.items.extend(other.items.iter().cloned());
        self.recorded &= other.recorded;
    }
}
