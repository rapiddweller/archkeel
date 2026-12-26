// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Raw linked evidence before common coverage checks.

use archkeel_facts::envelope::{CollectionState, CollectorFailure, Profile, Reply, ScopeStates};
use archkeel_facts::{GapFact, Record, Section};

// The comparison harness needs the raw reply before common coverage checks.
pub(crate) struct Observations {
    pub(crate) reply: Reply,
    windows: CollectionState,
    source_calls: CollectionState,
}

impl Observations {
    pub(crate) fn new(
        reply: Reply,
        windows: CollectionState,
        source_calls: CollectionState,
    ) -> Self {
        Self {
            reply,
            windows,
            source_calls,
        }
    }

    /// Build the published states once, after checking the raw evidence.
    pub(crate) fn finish(
        mut self,
        incomplete_windows: bool,
        inventory_warning: Option<&str>,
    ) -> Reply {
        let facts = self.reply.collection_mut();
        let coverage = &mut facts.coverage;
        if let Some(warning) = inventory_warning {
            let reason = format!(
                "Git may have missed source files. Fix the Git warning and scan again: {warning}"
            );
            let (_, gap) = Record::unknown_gap(&reason, None, "", GapFact::collection(&reason, ""));
            coverage.gaps.push(gap.clone());
            // Admission checks that each coverage gap equals its source record.
            if let Some(unknowns) = facts.sections.iter_mut().find_map(|section| match section {
                Section::Unknowns(records) => Some(records),
                _ => None,
            }) {
                unknowns.push(gap);
            } else {
                facts.sections.push(Section::Unknowns(vec![gap]));
            }
            coverage.full_scope = false;
            if self.source_calls == CollectionState::Complete {
                self.source_calls = CollectionState::Partial;
            }
        }
        let source = if coverage.full_scope {
            CollectionState::Complete
        } else {
            CollectionState::Partial
        };
        let unread_source = inventory_warning.is_some()
            || usize::try_from(coverage.files_parsed).ok() != Some(coverage.selected_files.len())
            || coverage.files_read != coverage.files_parsed;
        coverage.scope_states = Some(ScopeStates {
            source,
            windows: windows_state(self.windows, incomplete_windows, unread_source),
            source_calls: self.source_calls,
        });
        self.reply
    }
}

pub(crate) type Production = Result<Observations, CollectorFailure>;

/// Admission has checked the envelope. These claims still need an authorized producer.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ClaimFailure {
    UnregisteredConnector,
    UnregisteredWrittenTarget,
    Producer { profile: Profile, reason: String },
}

impl std::fmt::Display for ClaimFailure {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(match self {
            Self::UnregisteredConnector => "unregistered connector facts",
            Self::UnregisteredWrittenTarget => "unregistered written call target",
            Self::Producer { reason, .. } => reason,
        })
    }
}

pub(crate) fn no_navigation(explorer: bool) -> CollectionState {
    if explorer {
        CollectionState::Unsupported
    } else {
        CollectionState::NotRequested
    }
}

fn windows_state(
    producer_windows: CollectionState,
    incomplete_windows: bool,
    unread_source: bool,
) -> CollectionState {
    match producer_windows {
        CollectionState::Complete if incomplete_windows || unread_source => {
            CollectionState::Partial
        }
        state => state,
    }
}

#[cfg(test)]
#[path = "../tests/unit/observation_tests.rs"]
mod tests;
