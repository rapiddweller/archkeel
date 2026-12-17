// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The one list of the collection protocol versions that a native collector reads and writes.
//!
//! The host sends 16.0.0 to an explicit `collector_argv` and 17.0.0 to its built-in collector.
//! Version 18.0.0 adds `scope.exclude_test_sources` (AD-313). Version 19.0.0 is the request of the
//! native Python collector: the Python resolver with the interpreter block (AD-334). `Version::ALL`
//! is the list that the request schema, the reply encoder and the Python host share
//! (`tests/test_native_versions.py`).
//!
//! The versions 16 to 19 name the source of the request `source` (AD-4141). The versions 3, 8, 9
//! and 10 named it `snapshot`. They are retired: `RetiredVersion` lists them, and a request that
//! states one is refused with the version to send instead.

use crate::envelope_vocab::ProtocolVersion;

closed! {
    /// A request version that the host sends to a native collector.
    pub enum Version {
        /// Protocol 16, the oldest request.
        V16 = "16.0.0",
        /// Protocol 17.
        V17 = "17.0.0",
        /// Protocol 18: the scope can exclude test sources.
        V18 = "18.0.0",
        /// Protocol 19: the request of the native Python collector.
        V19 = "19.0.0",
    }
}

closed! {
    /// A request version that named the source `snapshot`. A collector refuses it.
    pub enum RetiredVersion {
        /// Replaced by 16.0.0.
        V3 = "3.0.0",
        /// Replaced by 17.0.0.
        V8 = "8.0.0",
        /// Replaced by 18.0.0.
        V9 = "9.0.0",
        /// Replaced by 19.0.0.
        V10 = "10.0.0",
    }
}

impl RetiredVersion {
    /// The version that a request must state instead.
    pub fn replacement(self) -> Version {
        match self {
            Self::V3 => Version::V16,
            Self::V8 => Version::V17,
            Self::V9 => Version::V18,
            Self::V10 => Version::V19,
        }
    }

    /// The refusal text of a request that states this version.
    pub fn refusal(self) -> String {
        format!(
            "collection protocol {} is retired: its request names the source `snapshot`; send {}, which names it `source`",
            self.as_str(),
            self.replacement().as_str()
        )
    }
}

impl Version {
    /// Whether the request scope carries `exclude_test_sources`.
    pub fn has_test_scope(self) -> bool {
        matches!(self, Self::V18 | Self::V19)
    }

    /// Whether the request is for the native Python collector. Only 19.0.0 carries the Python
    /// resolver, and 19.0.0 carries no other resolver.
    pub fn is_python(self) -> bool {
        self == Self::V19
    }

    /// The version of the compressed reply for this request version, or `None` when the version
    /// has no compressed reply of its own. Each native collector writes the 15.0.0 reply.
    /// A 16.0.0 request is answered as 17.0.0 (`reply_version`), with the same reply version.
    pub fn compressed(self) -> Option<ProtocolVersion> {
        match self {
            Self::V16 => None,
            Self::V17 | Self::V18 | Self::V19 => Some(ProtocolVersion::V15),
        }
    }
}

/// The request version that a collector answers for a request version: a 16.0.0 request is read as
/// 17.0.0. The compressed reply of each is 15.0.0 (`Version::compressed`, AD-3028).
pub fn reply_version(request: Version) -> Version {
    match request {
        Version::V16 | Version::V17 => Version::V17,
        Version::V18 => Version::V18,
        Version::V19 => Version::V19,
    }
}
