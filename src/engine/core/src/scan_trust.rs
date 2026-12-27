// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Producer checks shared by linked scans and the shell harness.

use std::sync::Arc;

use archkeel_admission::Ingested;
use archkeel_facts::data::file_sizes::FileSizeInventory;
use archkeel_facts::envelope::validation::library_family;
use archkeel_model::{Producer, Settings};

use super::frame_parts::CODE_DIGEST;
use super::types::{Trust, PRODUCER_NOT_VERIFIED};

/// Check that the reply names the linked collector, its library and the digest of this build.
pub(crate) fn linked_trust(
    collector: &'static str,
    file_sizes: Arc<FileSizeInventory>,
    namespace: String,
    reply: Option<&Ingested>,
) -> Trust {
    let Some(reply) = reply else {
        return no_reply(namespace);
    };
    let mut trust = collector_trust(namespace, reply, collector);
    if trust.settings.producer() == Producer::Trusted {
        trust.settings = trust.settings.with_shared_file_sizes(file_sizes);
    }
    trust
}

/// The harness can verify the build, but only the shell knows which collector ran (AD-390).
#[cfg(any(test, feature = "harness"))]
pub(crate) fn stage_one_shell_trust(namespace: String, reply: Option<&Ingested>) -> Trust {
    let Some(reply) = reply else {
        return no_reply(namespace);
    };
    collector_trust(namespace, reply, reply.facts().profile.as_str())
}

fn no_reply(namespace: String) -> Trust {
    Trust {
        settings: Settings::new(namespace, None, Vec::new()),
        gap: None,
    }
}

pub(super) fn requested_profile(
    reply: &Ingested,
    collector: &str,
) -> Option<archkeel_facts::profile_traits::AnalysisCapabilities> {
    (reply.facts().profile.as_str() == collector).then(|| reply.analysis_capabilities())
}

fn collector_trust(namespace: String, reply: &Ingested, collector: &str) -> Trust {
    let facts = reply.facts();
    let profile = requested_profile(reply, collector);
    let key = &facts.validation.standard_library;
    let Some(standard_library) = archkeel_admission::standard_library_at(key) else {
        let names = archkeel_admission::standard_library_everywhere(key)
            .into_iter()
            .map(str::to_owned)
            .collect();
        return Trust {
            settings: Settings::new(namespace, profile, names),
            gap: Some("the target has no standard library table".to_owned()),
        };
    };
    let standard_library = standard_library.into_iter().map(str::to_owned).collect();
    let settings = Settings::new(namespace, profile, standard_library);
    let adapter = &facts.adapter;
    if profile.is_some()
        && adapter.name == collector
        && library_family(key) == adapter.name
        && adapter.code_digest == CODE_DIGEST
    {
        return Trust {
            settings: settings.with_producer(Producer::Trusted),
            gap: None,
        };
    }
    Trust {
        settings,
        gap: Some(format!(
            "{PRODUCER_NOT_VERIFIED}: expected {collector} with code digest {CODE_DIGEST}, \
             got profile {}, adapter {} with code digest {} and library {key}",
            facts.profile.as_str(),
            adapter.name,
            adapter.code_digest
        )),
    }
}
