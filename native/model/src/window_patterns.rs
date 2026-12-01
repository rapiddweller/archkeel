// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Match closed pattern entries to the live, classified window inventory.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::window_patterns::{PatternBound, WindowKind, WindowPattern};
use archkeel_facts::data::PlatformGlobalRead;
use archkeel_facts::envelope::Facts;
use archkeel_facts::identity::sha256_hex;
use archkeel_facts::indirect_calls::{IndirectCall, IndirectCalls};
use archkeel_facts::{GapFact, Record};

use crate::needs::Needs;
use crate::window_approval::{Decision, WindowDecision};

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

/// The facts a reviewer can bind to a window pattern.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub(crate) struct PatternSite {
    /// The typed kind of the witness.
    #[schemars(with = "String")]
    window_kind: WindowKind,
    /// The module that contains the read.
    module: String,
    /// The path that contains the read.
    path: String,
    /// The content anchor, independent of source lines.
    anchor: String,
    /// The digest of the typed effect facts.
    witness: String,
    /// The global that the site reads.
    global: String,
    /// The files that can rebind this name.
    writers: Vec<String>,
    /// Outside files that write the exact name.
    named_writers: Vec<String>,
    /// Scanned files with a write that the collector cannot bound to a name.
    source_blockers: Vec<String>,
    /// The digest of the scanned HTML inventory.
    pages_digest: String,
}

type Inputs = BTreeMap<String, Option<String>>;
type Key<'a> = (&'a str, &'a str, &'a str);

impl PatternSite {
    fn key(&self) -> Key<'_> {
        (&self.module, &self.path, &self.anchor)
    }
}

pub(crate) fn observed<'f>(
    facts: &Facts,
    gaps: impl Iterator<Item = &'f Record<GapFact>>,
    needs: &Needs,
    launch_inputs: &Inputs,
) -> Vec<(&'f str, PatternSite, Option<Decision>)> {
    let mut gaps = gaps
        .filter(|gap| gap.data.data().platform_global.is_some())
        .peekable();
    if gaps.peek().is_none() {
        return Vec::new();
    }
    let inputs: BTreeMap<_, _> = facts
        .inputs
        .iter()
        .map(|i| (i.path.as_str(), i.digest.as_str()))
        .collect();
    let pages = inputs
        .iter()
        .filter(|(path, _)| page(path))
        .collect::<Vec<_>>();
    let Some(pages_digest) = digest(&pages) else {
        return Vec::new();
    };
    let sites: Vec<_> = gaps
        .filter_map(|gap| Some((gap.id.as_str(), site(gap, &inputs, &pages_digest)?)))
        .collect();
    let mut counts = BTreeMap::new();
    for (_, site) in &sites {
        *counts.entry(site.key()).or_insert(0usize) += 1;
    }
    let mut decisions = BTreeMap::new();
    for pattern in &needs.window_patterns {
        let launch = pattern.browser.as_ref().is_some_and(|browser| {
            browser.pages_digest == pages_digest
                && page(&browser.entry)
                && inputs.contains_key(browser.entry.as_str())
                && browser.inputs.iter().all(|(path, hash)| {
                    launch_inputs.get(path).and_then(Option::as_ref) == Some(hash)
                        && inputs
                            .get(path.as_str())
                            .is_none_or(|observed| *observed == hash)
                })
                && browser.absent_inputs.iter().all(|path| {
                    launch_inputs.get(path) == Some(&None) && !inputs.contains_key(path.as_str())
                })
        });
        let approved = pattern.is_approved();
        let members: BTreeMap<_, _> = pattern
            .members
            .iter()
            .map(|member| {
                (
                    (
                        member.module.as_str(),
                        member.path.as_str(),
                        member.anchor.as_str(),
                    ),
                    &member.witness,
                )
            })
            .collect();
        for (id, site) in &sites {
            let Some(witness) = members
                .get(&site.key())
                .filter(|_| pattern.window_kind == site.window_kind)
            else {
                continue;
            };
            let decision = if !approved || counts.get(&site.key()) != Some(&1) {
                Decision::Open
            } else if !launch || **witness != site.witness || !within(pattern, site, needs, facts) {
                Decision::Stale
            } else {
                Decision::Approved(WindowDecision {
                    premise_id: pattern.premise_id().to_owned(),
                    decided_by: pattern.decided_by,
                    authored_by: pattern.authored_by,
                    approved_by: pattern.approved_by.clone(),
                    pattern_id: Some(pattern.id().to_owned()),
                })
            };
            decisions
                .entry(*id)
                .and_modify(|prior| *prior = Decision::Open)
                .or_insert(decision);
        }
    }
    drop(counts);
    sites
        .into_iter()
        .map(|(id, site)| (id, site, decisions.remove(id)))
        .collect()
}

fn within(pattern: &WindowPattern, site: &PatternSite, needs: &Needs, facts: &Facts) -> bool {
    let owner = match &pattern.bound {
        PatternBound::Modules(modules) => modules.contains(&site.module),
        PatternBound::Component(expected) => {
            let mut owners = needs
                .components
                .iter()
                .filter(|component| crate::ownership::claims(component, &site.module));
            owners
                .next()
                .is_some_and(|owner| owner.id().as_text() == expected)
                && owners.next().is_none()
        }
    };
    owner
        && facts
            .files
            .iter()
            .any(|file| file.module.as_str() == site.module && file.rel_path == site.path)
        && pattern.browser.as_ref().is_some_and(|browser| {
            browser.globals.contains(&site.global)
                && !site
                    .named_writers
                    .iter()
                    .any(|path| browser.inputs.contains_key(path))
        })
}

fn site(
    gap: &Record<GapFact>,
    inputs: &BTreeMap<&str, &str>,
    pages_digest: &str,
) -> Option<PatternSite> {
    let GapFact::SourceResolutionGap(data) = &gap.data else {
        return None;
    };
    let PlatformGlobalRead {
        global,
        path,
        anchor,
        writers,
        named_writers,
        source_blockers,
    } = data.platform_global.as_deref()?;
    let with_digests = |paths: &std::collections::BTreeSet<String>| {
        paths
            .iter()
            .map(|path| Some((path.as_str().to_owned(), *inputs.get(path.as_str())?)))
            .collect::<Option<Vec<_>>>()
    };
    let observed = with_digests(writers)?;
    if observed.is_empty() || !data.runtime_hazard {
        return None;
    }
    Some(PatternSite {
        window_kind: WindowKind::TypescriptPlatformGlobalRebinding,
        module: data.module.as_ref()?.as_str().to_owned(),
        path: path.clone(),
        anchor: anchor.clone(),
        witness: digest(&(
            global,
            observed,
            named_writers,
            with_digests(source_blockers)?,
        ))?,
        global: global.clone(),
        writers: writers.iter().cloned().collect(),
        named_writers: named_writers.iter().cloned().collect(),
        source_blockers: source_blockers.iter().cloned().collect(),
        pages_digest: pages_digest.to_owned(),
    })
}

fn page(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, suffix)| {
        suffix.eq_ignore_ascii_case("html") || suffix.eq_ignore_ascii_case("htm")
    })
}

pub(crate) fn digest(value: &impl serde::Serialize) -> Option<String> {
    Some(sha256_hex(&serde_json::to_vec(value).ok()?))
}
