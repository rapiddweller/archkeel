// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Raw linked evidence before common coverage checks.

use archkeel_facts::envelope::{CollectionState, CollectorFailure, Profile, Reply, ScopeStates};

// The comparison harness needs the raw reply before common coverage checks.
pub(crate) struct Observations {
    pub(crate) reply: Reply,
    pub(crate) states: ScopeStates,
}

impl Observations {
    pub(crate) fn new(
        reply: Reply,
        windows: CollectionState,
        source_calls: CollectionState,
    ) -> Self {
        let source = if reply.facts.coverage.full_scope {
            CollectionState::Complete
        } else {
            CollectionState::Partial
        };
        Self {
            reply,
            states: ScopeStates {
                source,
                windows,
                source_calls,
            },
        }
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
