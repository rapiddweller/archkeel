// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Match contract entries to the Rust indirect call windows.

use std::collections::BTreeSet;

use archkeel_contract::window_patterns::{PatternBound, WindowKind, WindowPattern};
use archkeel_facts::identity::sha256_hex;
use archkeel_facts::indirect_calls::{IndirectCall, IndirectCalls};

use crate::window_approval::WindowDecision;

/// The comparison verdict for the production Rust call inventory.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
enum IndirectVerdict {
    Pass,
    Fail,
    Unknown,
}

/// The Rust windows observed by rustc, before this inventory replaces holder reach.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct IndirectReport {
    verdict: IndirectVerdict,
    complete: bool,
    milliseconds: Option<u64>,
    external_sites: u64,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    premise_ids: BTreeSet<String>,
    windows: Vec<IndirectWindow>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
struct IndirectWindow {
    #[serde(flatten)]
    call: IndirectCall,
    anchor: String,
    approval: Option<WindowDecision>,
}

pub(crate) fn indirect_report(
    inventory: &IndirectCalls,
    patterns: &[WindowPattern],
    owns: impl Fn(&str, &str) -> bool,
) -> IndirectReport {
    let windows: Vec<_> = inventory
        .sites
        .iter()
        .map(|call| {
            let anchor = digest(&call.site).unwrap_or_default();
            let approval = indirect_approval(call, &anchor, patterns, &owns);
            IndirectWindow {
                call: call.clone(),
                anchor,
                approval,
            }
        })
        .collect();
    let verdict = if windows.iter().any(|window| window.approval.is_none()) {
        IndirectVerdict::Fail
    } else if inventory.complete {
        IndirectVerdict::Pass
    } else {
        IndirectVerdict::Unknown
    };
    let premise_ids = windows
        .iter()
        .filter(|_| verdict == IndirectVerdict::Pass)
        .filter_map(|window| Some(window.approval.as_ref()?.premise_id.clone()))
        .collect();
    IndirectReport {
        verdict,
        complete: inventory.complete,
        milliseconds: inventory.milliseconds,
        external_sites: inventory.external_sites,
        premise_ids,
        windows,
    }
}

pub(crate) fn indirect_approval(
    call: &IndirectCall,
    anchor: &str,
    patterns: &[WindowPattern],
    owns: impl Fn(&str, &str) -> bool,
) -> Option<WindowDecision> {
    let module = call.module.as_deref()?;
    let witness = call.witness.as_deref()?;
    let mut entries = patterns
        .iter()
        .filter(|pattern| pattern.window_kind == WindowKind::RustDispatch)
        .filter_map(|pattern| {
            let member = pattern.members.iter().find(|member| {
                member.module == module
                    && member.path == call.site.owner_file
                    && member.anchor == anchor
            })?;
            Some((pattern, member))
        });
    let (Some((entry, member)), None) = (entries.next(), entries.next()) else {
        return None;
    };
    let covers = match &entry.bound {
        PatternBound::Modules(modules) => modules.contains(module),
        PatternBound::Component(expected) => owns(module, expected),
    };
    if !covers || !entry.is_approved() || member.witness != witness {
        return None;
    }
    Some(WindowDecision {
        premise_id: entry.premise_id().to_owned(),
        decided_by: entry.decided_by,
        authored_by: entry.authored_by,
        approved_by: entry.approved_by.clone(),
        pattern_id: Some(entry.id().to_owned()),
    })
}

pub(crate) fn digest(value: &impl serde::Serialize) -> Option<String> {
    Some(sha256_hex(&serde_json::to_vec(value).ok()?))
}
