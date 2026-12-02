// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The report of the page load boundary under one contract's premise (AD-2460).

use std::collections::BTreeMap;

use archkeel_contract::PremiseName;
use archkeel_facts::identity::{outside_script_id, sha256_hex};
use archkeel_facts::page_load::{PageLoad, PageLoadTarget};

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
    pub(crate) fn read(graph: &Graph, static_serving: bool) -> Self {
        let mut boundary = Self::default();
        if !graph.settings().door_rules() {
            return boundary;
        }
        for load in graph.observed().page_loads.iter().flatten() {
            match &load.target {
                PageLoadTarget::File {
                    path,
                    outside_write: Some(line),
                } if static_serving => {
                    boundary.uses_static_serving = true;
                    boundary.add_window(load, path, *line);
                }
                PageLoadTarget::File { .. } if static_serving => {
                    boundary.uses_static_serving = true
                }
                PageLoadTarget::File { .. } => boundary.gaps.push(load_gap(
                    load,
                    "the contract does not state static serving for the page",
                )),
                PageLoadTarget::Inline { write: Some(line) } => {
                    boundary.add_window(load, &load.page, *line);
                }
                PageLoadTarget::Inline { write: None } => {}
                PageLoadTarget::Unresolved(reason) => boundary.gaps.push(load_gap(load, reason)),
            }
        }
        boundary
    }

    fn add_window(&mut self, load: &PageLoad, path: &str, line: i64) {
        let id = outside_script_id(path);
        self.windows.entry(id.clone()).or_insert_with(|| Window {
            id,
            cause: format!(
                "Script {path} reached from {} can write a global",
                load.page
            ),
            action: "Remove the global write. Approval requires a typed global-name witness.",
            evidence: Vec::new(),
            file: Some(path.to_owned()),
            line: Some(line),
            runtime_site: None,
            approval: None,
            diagnosis: None,
        });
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
        rust_dispatch: None,
        evidence: Vec::new(),
    }
}
