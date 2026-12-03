// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The report of the page load boundary under one contract's premise (AD-2460).

use std::collections::BTreeMap;

use archkeel_contract::window_patterns::WindowPattern;
use archkeel_contract::PremiseName;
use archkeel_facts::data::{RuntimeSite, RuntimeSiteKind, RuntimeWitness};
use archkeel_facts::identity::sha256_hex;
use archkeel_facts::page_load::{PageLoad, PageLoadTarget, PageWrite};

use crate::causes::Cause;
use crate::gap_class::{Doubt, Scoped};
use crate::gaps::{CoverageGap, Window};
use crate::graph::Graph;
use crate::reason::Reason;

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
                    outside_write: Some(write),
                } if static_serving => {
                    boundary.uses_static_serving = true;
                    boundary.add_window(load, path, "", write);
                }
                PageLoadTarget::File { .. } if static_serving => {
                    boundary.uses_static_serving = true
                }
                PageLoadTarget::File { .. } => boundary.gaps.push(load_gap(
                    load,
                    "the contract does not state static serving for the page",
                )),
                PageLoadTarget::Inline { write: Some(write) } => {
                    boundary.add_window(load, &load.page, &write.id, write);
                }
                PageLoadTarget::Inline { write: None } => {}
                PageLoadTarget::Unresolved(reason) => boundary.gaps.push(load_gap(load, reason)),
            }
        }
        for window in boundary.windows.values_mut() {
            let Some(site) = &window.runtime_site else {
                continue;
            };
            window.approval = crate::window_patterns::site_approval(
                site,
                RuntimeSiteKind::TypeScriptOutsideScript,
                1,
                patterns,
            );
            if window.approval.is_some() {
                window.action = "Accepted under a contract decision.";
            }
        }
        boundary
    }

    fn add_window(&mut self, load: &PageLoad, path: &str, caller: &str, write: &PageWrite) {
        let runtime_site = write.global_names.as_ref().map(|names| RuntimeSite {
            path: path.to_owned(),
            caller: caller.to_owned(),
            witness: RuntimeWitness::GlobalNames(names.clone()),
        });
        if let Some(window) = self.windows.get_mut(&write.id) {
            // A file can load as both a classic script and a module.
            if window.runtime_site != runtime_site {
                window.runtime_site = None;
            }
            return;
        }
        self.windows.insert(
            write.id.clone(),
            Window {
                id: write.id.clone(),
                cause: format!(
                    "Script {path} reached from {} can write a global",
                    load.page
                ),
                action:
                    "Remove the global write or approve the exact site with a global-name witness.",
                evidence: Vec::new(),
                file: Some(path.to_owned()),
                line: Some(write.line),
                window_kind: None,
                runtime_site,
                approval: None,
                diagnosis: None,
            },
        );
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
