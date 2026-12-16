// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The `Ingest` request: admission validates the collector reply once.

use archkeel_admission::Ingested;

/// What the engine knows of the reply.
#[derive(Debug)]
pub(crate) enum ReplyState {
    /// Valid: its file count.
    Ingested(usize),
    /// Admission refused the reply.
    Refused(String),
}

/// The state of a reply that admission validated or refused: the bytes of a request, or the
/// typed reply of the collector in the core process (AD-406). Both admission paths run the
/// same validation, so the two give the same state for the same facts.
pub(crate) fn collected(validated: Result<Ingested, String>) -> (ReplyState, Option<Ingested>) {
    match validated {
        Ok(ingested) => {
            let files = ingested.facts().files.len();
            (ReplyState::Ingested(files), Some(ingested))
        }
        Err(message) => (ReplyState::Refused(message), None),
    }
}
