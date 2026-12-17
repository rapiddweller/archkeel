// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Typed run inputs shared between `dual_run` and `dual_run_join`.

use std::sync::Arc;

use archkeel_admission::Ingested;
use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_facts::data::file_sizes::FileSizeInventory;
#[cfg(any(test, feature = "harness"))]
use archkeel_model::Producer;
use archkeel_model::Settings;

use crate::contract::{ContractInput, RunTree};

use super::frame_parts::Collect;

/// The reply of a run: none, the bytes of a request, or the reply of the collector that the core
/// ran in its own process (AD-406). Only the scan request makes the last one.
pub(crate) enum ReplyInput {
    #[cfg(any(test, feature = "harness"))]
    Absent,
    #[cfg(any(test, feature = "harness"))]
    Bytes(Vec<u8>),
    Collected(Box<Result<Ingested, String>>),
}

impl ReplyInput {
    #[cfg(any(test, feature = "harness"))]
    pub(crate) fn bytes(reply: Option<Vec<u8>>) -> ReplyInput {
        reply.map_or(ReplyInput::Absent, ReplyInput::Bytes)
    }
}

/// The shell uses these first words to identify a reply whose producer cannot be verified.
pub(crate) const PRODUCER_NOT_VERIFIED: &str = "producer not verified";

/// The settings for the reply and the reason it cannot supply evidence, if any.
pub(crate) struct Trust {
    pub(crate) settings: Settings,
    pub(crate) gap: Option<String>,
}

/// The trust inputs of each request kind.
pub(crate) enum RunTrust {
    Linked {
        collector: &'static str,
        file_sizes: Arc<FileSizeInventory>,
    },
    #[cfg(any(test, feature = "harness"))]
    ShellCheck { base: Option<Vec<u8>> },
    #[cfg(any(test, feature = "harness"))]
    Harness {
        profile: String,
        standard_library: Vec<String>,
        producer: Producer,
    },
}

/// A further part of a system run (D1): its id, the reply of its collector, the settings that its trust decided and
/// what its frame rows need. The primary part is the `Run` itself.
pub(crate) struct ExtraPart {
    pub(crate) id: String,
    pub(crate) namespace: String,
    pub(crate) reply: Ingested,
    pub(crate) trust: Trust,
    pub(crate) roots: Vec<String>,
    pub(crate) snapshot: archkeel_facts::request::SourceInput,
    pub(crate) entry_points: Option<archkeel_facts::data::entry_points::EntryPoints>,
    /// The request that the core derived for this part and the digest of its contract files.
    pub(crate) collect: Collect,
}

/// The inputs of a scan, harness dual run, or shell check to the one engine path.
pub(crate) struct Run {
    pub(crate) window_reviews: Option<archkeel_eval::WindowReviews>,
    pub(crate) explorer: bool,
    pub(crate) deployment: crate::connectors::Deployment,
    pub(crate) topology: bool,
    pub(crate) case: String,
    pub(crate) path: String,
    pub(crate) contract: Vec<u8>,
    pub(crate) tree: RunTree,
    pub(crate) reply: ReplyInput,
    pub(crate) sections: Vec<archkeel_report::Section>,
    pub(crate) namespace: String,
    pub(crate) roots: Vec<String>,
    /// True when the frame names the report payload part (the dual run).
    pub(crate) report: bool,
    /// Request a static presentation of the same ruling in the frame.
    /// The reserved id of the mandatory rule in this linked scan.
    pub(crate) fixed_runtime_load: Option<FixedRuntimeLoadRule>,
    pub(crate) trust: RunTrust,
    /// The `collect` part of the self-test of a scan request (AD-406); `None` for the others.
    pub(crate) collect: Option<Collect>,
    /// The provenance documents that a scan request read (AD-466); `None` for the others.
    pub(crate) documents: Option<crate::provenance::Documents>,
    /// The SDK libraries of the profile that a contract can forbid by name (`reference.namespace`).
    pub(crate) sdk_libraries: Vec<String>,
    /// The coverage gap of a scan that left test files out by default (AD-1119).
    pub(crate) scope_hold: Option<String>,
    /// The entry points of an Explorer scan, or none when its language has no reader (#2040).
    pub(crate) entry_points: Option<archkeel_facts::data::entry_points::EntryPoints>,
    /// The id of the primary part and the further parts of a system run: the model joins them and every row of the
    /// frame names its part. Empty for a single scan, whose frame carries no `part`.
    pub(crate) part_id: Option<String>,
    pub(crate) others: Vec<ExtraPart>,
}

/// The settings of a run: the trusted settings, bound to the root contract and to the scan roots.
/// No roots narrow the run: a receipt that needs them names `Part::ScanRoots`.
pub(crate) fn settings_of(
    settings: Settings,
    input: &ContractInput,
    roots: Vec<String>,
) -> Settings {
    let settings = settings.with_contract_source(&input.path, &input.bytes);
    if roots.is_empty() {
        settings
    } else {
        settings.with_roots(roots)
    }
}
