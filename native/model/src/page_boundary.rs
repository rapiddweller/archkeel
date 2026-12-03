// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The report of the page load boundary under one contract's premise (AD-2460).

use std::collections::BTreeMap;

use archkeel_contract::window_patterns::WindowPattern;
use archkeel_contract::PremiseName;
use archkeel_facts::data::RuntimeSiteKind;
use archkeel_facts::identity::sha256_hex;
use archkeel_facts::page_load::{PageLoad, PageLoadTarget, PageWrite};

use crate::causes::Cause;
use crate::gap_class::{Doubt, Scoped};
use crate::gaps::{CoverageGap, Window};
use crate::graph::Graph;
use crate::reason::Reason;
use crate::window_patterns::SiteMatches;

pub(crate) const STATIC_SERVING: PremiseName = PremiseName::StaticPagesServedFromTheirDirectory;

#[derive(Debug, Default)]
pub(crate) struct PageBoundary {
    pub(crate) windows: BTreeMap<String, Window>,
    pub(crate) gaps: Vec<CoverageGap>,
    pub(crate) uses_static_serving: bool,
}

impl PageBoundary {
    pub(crate) fn read(graph: &Graph, static_serving: bool, patterns: &[WindowPattern]) -> Self {
        let mut boundary = Self::default();
        if !graph.settings().door_rules() {
            return boundary;
        }
        for load in graph.observed().page_loads.iter().flatten() {
            match &load.target {
                PageLoadTarget::File {
                    path,
                    outside_writes,
                } if static_serving => {
                    boundary.uses_static_serving = true;
                    boundary.add_windows(load, path, outside_writes);
                }
                PageLoadTarget::File { .. } => boundary.gaps.push(load_gap(
                    load,
                    "the contract does not state static serving for the page",
                )),
                PageLoadTarget::Inline { writes } => {
                    boundary.add_windows(load, &load.page, writes);
                }
                PageLoadTarget::Unresolved(reason) => boundary.gaps.push(load_gap(load, reason)),
            }
        }
        let kind = RuntimeSiteKind::TypescriptOutsideScript;
        let sites = boundary
            .windows
            .values()
            .map(|window| window.runtime_site.as_ref());
        let matches = SiteMatches::new(sites.clone().flatten().map(|site| (kind, site)));
        let bound: Vec<_> = sites
            .map(|site| site.map(|site| matches.bind(site, kind, patterns)))
            .collect();
        for (window, observation) in boundary.windows.values_mut().zip(bound) {
            let Some((site, approval)) = observation else {
                continue;
            };
            window.runtime_site = Some(site);
            window.approval = approval;
            if window.approval.is_some() {
                window.action = "Accepted under a contract decision.";
            }
        }
        boundary
    }

    fn add_windows(&mut self, load: &PageLoad, path: &str, writes: &[PageWrite]) {
        for write in writes {
            let Some(site) = &write.site else {
                self.gaps.push(load_gap(
                    load,
                    &format!(
                        "cannot measure the global operation in {path}:{}",
                        write.line
                    ),
                ));
                continue;
            };
            // A written operation can be reached from more than one load.
            self.windows
                .entry(write.id.clone())
                .or_insert_with(|| Window {
                    id: write.id.clone(),
                    cause: format!(
                        "Script {path} reached from {} can write a global",
                        load.page
                    ),
                    action: "Remove the global write or approve the exact operation.",
                    evidence: Vec::new(),
                    file: Some(path.to_owned()),
                    line: Some(write.line),
                    window_kind: Some(RuntimeSiteKind::TypescriptOutsideScript),
                    runtime_site: Some(site.clone()),
                    approval: None,
                    diagnosis: None,
                });
        }
    }

    pub(crate) fn hold(&self) -> Option<Reason> {
        Scoped::of(
            self.gaps.iter().map(|gap| gap.id.clone()).collect(),
            vec![Doubt::WindowInventory],
        )
        .map(|scoped| Cause::ScopedGaps(scoped).into())
    }
}

fn load_gap(load: &PageLoad, reason: &str) -> CoverageGap {
    let url = load
        .url
        .as_deref()
        .map_or_else(String::new, |url| format!(" ({url})"));
    let title = format!(
        "Page {}: {}:{}{url}: {reason}",
        load.page, load.source, load.line
    );
    CoverageGap {
        id: format!("PAGE-LOAD-{}", sha256_hex(title.as_bytes())),
        title,
        kind: archkeel_facts::vocab::Kind::CollectionGap
            .as_str()
            .to_owned(),
        source: None,
        module: None,
        whole: false,
        window_inventory_incomplete: true,
        evidence: Vec::new(),
    }
}
