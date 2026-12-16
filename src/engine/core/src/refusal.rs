// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A typed refusal on stderr is not a ruling, a frame, or partial facts (AD-420).

use crate::dual_run::StopKind;

#[derive(Debug)]
pub(crate) enum Error {
    Request(String),
    Refused(archkeel_collect::Refusal),
}

/// The protocol word of the refusal on stderr: the one version.
#[derive(::serde::Serialize, ::schemars::JsonSchema)]
enum Protocol {
    #[serde(rename = "archkeel-core-refusal-1")]
    V1,
}

/// The one typed refusal that the core writes on stderr; the shell reads it against the schema
/// generated from this type (`frame_schema::refusal_schema`).
#[derive(::serde::Serialize, ::schemars::JsonSchema)]
pub(crate) struct Refusal<'a> {
    protocol: Protocol,
    kind: StopKind,
    subject: &'a str,
    reason: &'a str,
}

impl From<String> for Error {
    fn from(reason: String) -> Self {
        Self::Request(reason)
    }
}

impl Error {
    /// The scan cannot use its contract.
    pub(crate) fn contract(reason: impl Into<String>) -> Self {
        Self::Refused(archkeel_collect::Refusal::contract(reason))
    }

    /// The human-readable reason without JSON protocol wrapping.
    pub(crate) fn reason(&self) -> &str {
        match self {
            Self::Request(reason) => reason,
            Self::Refused(refusal) => &refusal.reason,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Request(reason) => write!(out, "archkeel-core: {reason}"),
            Self::Refused(refusal) => {
                let line = serde_json::to_string(&Refusal {
                    protocol: Protocol::V1,
                    kind: refusal.kind.into(),
                    subject: refusal.part,
                    reason: &refusal.reason,
                })
                .map_err(|_| std::fmt::Error)?;
                out.write_str(&line)
            }
        }
    }
}
