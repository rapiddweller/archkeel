// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Bind the linked collector and the caller's approval input to one scan.

use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

use archkeel_facts::envelope::validation::library_family;
use archkeel_model::{Producer, Settings, WindowApprovals};
use archkeel_store::Ingested;
use serde::Deserialize;

use crate::dual_run::{Trust, TrustOf, CODE_DIGEST};

/// The prefix of the reason that names an unverified collector.
pub(crate) const PRODUCER_NOT_VERIFIED: &str = "producer not verified";

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ApprovalInput {
    path: PathBuf,
    sha256: String,
}

impl ApprovalInput {
    fn read(&self) -> WindowApprovals {
        const LIMIT: u64 = 1 << 20;
        let mut bytes = Vec::new();
        if self.path.is_absolute()
            && self.path.is_file()
            && File::open(&self.path)
                .and_then(|file| file.take(LIMIT + 1).read_to_end(&mut bytes))
                .is_ok_and(|size| u64::try_from(size).is_ok_and(|size| size <= LIMIT))
        {
            return WindowApprovals::checked(&bytes, &self.sha256);
        }
        WindowApprovals::default()
    }
}

pub(crate) fn in_process(collector: &'static str, approvals: Option<ApprovalInput>) -> TrustOf {
    Box::new(move |namespace, reply: Option<&Ingested>| {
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
            let approvals = approvals.map_or_else(WindowApprovals::default, |input| input.read());
            return Trust {
                settings: settings
                    .with_producer(Producer::Trusted)
                    .with_window_approvals(approvals),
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
    })
}
