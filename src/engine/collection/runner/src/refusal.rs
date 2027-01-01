// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Typed refusals shared by the scan composition and the collector thread (AD-420).

/// The first words of each refusal; the shell counts them.
const REFUSED: &str = "collect";

/// One project whose manifest or producer could not supply observations.
pub struct ProjectFailure {
    /// Stable scope label in the inventory.
    pub id: String,
    /// Repository-relative source of the project settings.
    pub manifest: String,
    /// Original project diagnostic.
    pub reason: String,
}

/// A part that the in-process path cannot run, by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// The part of the input that the collector refuses.
    pub part: &'static str,
    /// Why the collector refuses it.
    pub reason: String,
    /// How the shell must treat the refusal.
    pub kind: RefusalKind,
}

impl Refusal {
    pub(crate) fn project(reason: impl Into<String>) -> Self {
        Self {
            kind: RefusalKind::Project,
            part: "collector",
            reason: reason.into(),
        }
    }

    /// The contract parts of a directory name no single project, and no `scan` selects one.
    pub fn no_single_project(reason: impl Into<String>) -> Self {
        Self {
            kind: RefusalKind::NoSingleProject,
            ..Self::contract(reason)
        }
    }

    /// The scan cannot use its contract.
    pub fn contract(reason: impl Into<String>) -> Self {
        Self {
            part: "contract",
            reason: reason.into(),
            kind: RefusalKind::Contract,
        }
    }
}

/// Whether the shell can use its stage 1 path, or must stop without an artifact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusalKind {
    /// The input uses a feature that this binary does not support.
    Unsupported,
    /// An independent project producer failed before submitting any facts.
    Project,
    /// The directory holds no project, or projects of more than one language, and no `scan` names one.
    NoSingleProject,
    /// The scan cannot proceed with its contract input.
    Contract,
    /// The parse of the input exceeds the work limit.
    ParseWork,
    /// A snapshot requires a readable Git commit.
    GitHeadUnavailable,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.kind {
            RefusalKind::ParseWork => write!(out, "{REFUSED}: {}", self.reason),
            RefusalKind::Project
            | RefusalKind::NoSingleProject
            | RefusalKind::Unsupported
            | RefusalKind::Contract
            | RefusalKind::GitHeadUnavailable => write!(
                out,
                "{REFUSED}: unsupported: {}: {}",
                self.part, self.reason
            ),
        }
    }
}

/// The project detection cannot name the one project of a directory.
pub(crate) fn no_single_project(reason: impl Into<String>) -> Refusal {
    Refusal {
        kind: RefusalKind::NoSingleProject,
        ..refused("config", reason)
    }
}

pub(crate) fn refused(part: &'static str, reason: impl Into<String>) -> Refusal {
    Refusal {
        part,
        reason: reason.into(),
        kind: RefusalKind::Unsupported,
    }
}
