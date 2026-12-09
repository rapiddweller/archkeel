// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The trust of a collected reply: the core ran this collector itself.

use std::sync::Arc;

use archkeel_facts::data::file_sizes::FileSizeInventory;
use archkeel_facts::envelope::validation::library_family;
use archkeel_model::{Producer, Settings};
use archkeel_store::Ingested;

use crate::dual_run::{Trust, CODE_DIGEST};
pub(crate) const PRODUCER_NOT_VERIFIED: &str = "producer not verified";

/// The trust of the scan request: the reply comes from the collector that this process ran.
/// The reply must still name the collector of the profile that ran and the code digest of this
/// build; anything else names the whole contract.
#[cfg(test)]
pub(crate) fn in_process(
    collector: &'static str,
    file_sizes: FileSizeInventory,
) -> impl FnOnce(String, Option<&Ingested>) -> Trust {
    in_process_shared(collector, Arc::new(file_sizes))
}

/// Same trust verification as `in_process`, sharing one `Arc<FileSizeInventory>` across parts.
pub(crate) fn in_process_shared(
    collector: &'static str,
    file_sizes: Arc<FileSizeInventory>,
) -> impl FnOnce(String, Option<&Ingested>) -> Trust {
    move |namespace, reply: Option<&Ingested>| {
        let Some(reply) = reply else {
            return Trust {
                settings: Settings::new(namespace, String::new(), Vec::new()),
                gap: None,
            };
        };
        let facts = &reply.reply().facts;
        let key = facts.validation.standard_library.clone();
        let Some(standard_library) = archkeel_store::standard_library_at(&key) else {
            let names = archkeel_store::standard_library_everywhere(&key)
                .into_iter()
                .map(str::to_owned)
                .collect();
            return Trust {
                settings: Settings::new(namespace, collector.to_owned(), names),
                gap: Some("the target has no standard library table".to_owned()),
            };
        };
        let standard_library = standard_library.into_iter().map(str::to_owned).collect();
        let settings = Settings::new(namespace, collector.to_owned(), standard_library);
        let adapter = &facts.adapter;
        if facts.profile.as_str() == collector
            && adapter.name == collector
            && library_family(&key) == adapter.name
            && adapter.code_digest == CODE_DIGEST
        {
            return Trust {
                settings: settings
                    .with_producer(Producer::Trusted)
                    .with_shared_file_sizes(file_sizes),
                gap: None,
            };
        }
        Trust {
            settings,
            gap: Some(format!(
                "{PRODUCER_NOT_VERIFIED}: the core ran the collector for {} and its \
                 reply names the adapter {} with the code digest {}",
                collector, adapter.name, adapter.code_digest
            )),
        }
    }
}
