// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The exact identity that an independent approval binds (AD-1810).

use archkeel_contract::TrojanHorseReach;
use archkeel_facts::data::TrojanHorseForm;
use archkeel_facts::envelope::{Dirty, Source};
use archkeel_facts::identity::sha256_hex;
use archkeel_facts::vocab::SiteNamespace;
use serde::{Deserialize, Serialize};

use crate::door_match::TrojanHorse;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ApprovalSite {
    entry_digest: String,
    contract_path: String,
    path: String,
    kind: TrojanHorseForm,
    source_digest: String,
    commit: String,
}

impl ApprovalSite {
    pub(crate) fn of(
        declaration: &TrojanHorseReach,
        horse: &TrojanHorse<'_>,
        horses: &[TrojanHorse<'_>],
        source: &Source,
        path: Option<&str>,
        contract: Option<(&str, &str)>,
    ) -> Option<Self> {
        let kind = horse.form?;
        let (contract_path, contract_digest) = contract?;
        if !*declaration.user_code()
            || !matches!(kind, TrojanHorseForm::Eval | TrojanHorseForm::Exec)
            || !matches!(
                horse.namespace,
                Some(SiteNamespace::Fresh | SiteNamespace::Unknown)
            )
            || declaration.scope().is_none()
            || declaration.statement().is_none()
            || declaration.site_count().is_some_and(|count| count != 1)
            || !declaration.covers().is_empty()
            || source.dirty != Dirty::Known(false)
            || !matches!(source.git_head.len(), 40 | 64)
            || !crate::door_match::unique_anchor(horses, declaration, kind)
        {
            return None;
        }
        let id = declaration.id().as_text();
        let entry = format!("archkeel-window-v1:{contract_digest}:{id}");
        Some(Self {
            entry_digest: sha256_hex(entry.as_bytes()),
            contract_path: contract_path.to_owned(),
            path: path?.to_owned(),
            kind,
            source_digest: source.source_digest.clone(),
            commit: source.git_head.clone(),
        })
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Approval {
    site: ApprovalSite,
    pr: u64,
    author: u64,
    reviewer: u64,
}

/// Evidence from an explicit trusted caller, after checking the digest of its bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowApprovals {
    approvals: Vec<Approval>,
}

impl WindowApprovals {
    /// Read only evidence whose bytes match the digest supplied by the trusted caller.
    pub fn checked(bytes: &[u8], digest: &str) -> Self {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Document {
            approvals: Vec<Approval>,
        }
        if sha256_hex(bytes) != digest {
            return Self::default();
        }
        serde_json::from_slice::<Document>(bytes).map_or_else(
            |_| Self::default(),
            |doc| Self {
                approvals: doc.approvals,
            },
        )
    }

    pub(crate) fn accepts(&self, site: &ApprovalSite) -> bool {
        let mut entries = self
            .approvals
            .iter()
            .filter(|approval| approval.site.entry_digest == site.entry_digest);
        entries.next().is_some_and(|approval| {
            entries.next().is_none()
                && &approval.site == site
                && approval.pr > 0
                && approval.author > 0
                && approval.reviewer > 0
                && approval.author != approval.reviewer
        })
    }
}
