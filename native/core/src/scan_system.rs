// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read scan inputs and construct the trust and links for a collected reply.

use archkeel_collect::{Identity, Over, Scanned};
use archkeel_facts::data::file_sizes::FileSizeInventory;
use archkeel_facts::envelope::validation::library_family;
use archkeel_model::{Producer, Settings};
use archkeel_store::Ingested;
use serde::Deserialize;

use crate::baseline_frame;
use crate::dual_run::{self, Trust, CODE_DIGEST};
pub(crate) const PRODUCER_NOT_VERIFIED: &str = "producer not verified";

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PartOfRequest {
    /// The repository path of the system document.
    pub(super) document: String,
    /// The link from the page of the part to the page of the system, as the publisher writes it.
    #[serde(default)]
    pub(super) href: Option<String>,
}
/// The baseline of the request: the file read through the safe reader of the inside contracts
/// (a regular file inside the repository, not a link), checked by the contract crate. A file that
/// is absent, too large or damaged is a reason, not a silent "nothing accepted" (AD-546).
pub(super) fn baseline_input(
    scanned: &Scanned,
    path: Option<String>,
    write: bool,
) -> Option<baseline_frame::Input> {
    let read = path.map(|path| {
        let limit = u64::try_from(archkeel_contract::policy::MAX_BASELINE_BYTES).unwrap_or(0);
        let file = match scanned.read_inside(&path, limit) {
            Ok(Some((_, bytes))) => archkeel_contract::policy::parse_baseline(&bytes)
                .map_err(|error| format!("{path}: {error}")),
            Ok(None) => Err(format!(
                "{path}: not a regular file inside the repository, or not readable"
            )),
            Err(Over(_)) => Err(format!("{path}: more than {limit} bytes")),
        };
        (path, file)
    });
    match (read, write) {
        (None, false) => None,
        (None, true) => Some(baseline_frame::Input::Write),
        (Some((path, file)), false) => Some(baseline_frame::Input::Compare { path, file }),
        (Some((path, file)), true) => Some(baseline_frame::Input::CompareAndWrite { path, file }),
    }
}

/// The trust of the scan request: the reply comes from the collector that this process ran.
/// The reply must still name the collector of the profile that ran and the code digest of this
/// build; anything else names the whole contract.
pub(crate) fn in_process(
    collector: &'static str,
    file_sizes: FileSizeInventory,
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
                    .with_file_sizes(file_sizes),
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

/// Read the report links for a part without adding them to the published frame.
pub(super) fn part_of(
    asked: &PartOfRequest,
    identity: &Identity<'_>,
) -> Result<dual_run::PartOf, String> {
    let document = Identity {
        config: &asked.document,
        ..*identity
    };
    let refused = |why: &str| format!("collect: unsupported: --part-of {}: {why}", asked.document);
    let system = match archkeel_collect::read_system(&document) {
        Ok(Some(system)) => system,
        Ok(None) => {
            return Err(refused(
                "not a system document (a .json file of kind system)",
            ))
        }
        Err(refusal) => return Err(refused(&refusal.reason)),
    };
    let part = system
        .parts
        .iter()
        .find(|part| part.config == identity.config)
        .ok_or_else(|| {
            refused(&format!(
                "no part names the configuration {}; name the system document of this part",
                identity.config
            ))
        })?;
    Ok(dual_run::PartOf {
        system: system.title.clone(),
        part: part.title.clone(),
        href: asked.href.clone(),
    })
}
