// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Raw linked evidence before common coverage checks.

use archkeel_facts::envelope::{CollectionState, CollectorFailure, Reply};

// The comparison harness needs the raw reply before common coverage checks.
pub(crate) struct Observations {
    pub(crate) reply: Reply,
    pub(crate) windows: Option<CollectionState>,
    pub(crate) source_calls: CollectionState,
}

pub(crate) type Production = Result<Observations, CollectorFailure>;
