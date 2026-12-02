// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The report of the page load boundary under one contract's premise (AD-2460).

use std::collections::BTreeMap;

use archkeel_contract::{Contract, PremiseName, SiteKind};
use archkeel_facts::identity::{outside_script_id, sha256_hex};
use archkeel_facts::page_load::{PageLoad, PageLoadTarget};

use crate::causes::Cause;
use crate::gap_class::{Doubt, Scoped};
use crate::gaps::{CoverageGap, Window};
use crate::graph::Graph;
use crate::model::Model;
use crate::reason::Reason;
use crate::window_approval::{file_decision, Decision};

pub(crate) const STATIC_SERVING: PremiseName = PremiseName::StaticPagesServedFromTheirDirectory;

#[derive(Debug, Default)]
pub(crate) struct PageBoundary {
    pub(crate) windows: BTreeMap<String, Window>,
    pub(crate) gaps: Vec<CoverageGap>,
    pub(crate) uses_static_serving: bool,
}

impl PageBoundary {
    pub(crate) fn read(contract: &Contract, graph: &Graph) -> Self {
        let mut boundary = Self::default();
        if !graph.settings().door_rules() {
            return boundary;
        }
        let static_serving = crate::premises::declares(contract, STATIC_SERVING);
        for load in graph.observed().page_loads.iter().flatten() {
            match &load.target {
                PageLoadTarget::File {
                    path,
                    outside_write: Some(line),
                } if static_serving => {
                    boundary.uses_static_serving = true;
                    boundary.add_window(contract, load, path, *line);
                }
                PageLoadTarget::File { .. } if static_serving => {
                    boundary.uses_static_serving = true
                }
                PageLoadTarget::File { .. } => boundary.gaps.push(load_gap(
                    load,
                    "the contract does not state static serving for the page",
                )),
                PageLoadTarget::Inline { write: Some(line) } => {
                    boundary.add_window(contract, load, &load.page, *line);
                }
                PageLoadTarget::Inline { write: None } => {}
                PageLoadTarget::Unresolved(reason) => boundary.gaps.push(load_gap(load, reason)),
            }
        }
        boundary
    }

    fn add_window(&mut self, contract: &Contract, load: &PageLoad, path: &str, line: i64) {
        let id = outside_script_id(path);
        self.windows.entry(id.clone()).or_insert_with(|| {
            let decision = contract
                .declarations()
                .iter()
                .flat_map(|items| items.window_approvals())
                .find(|approval| {
                    approval.kind == SiteKind::TypescriptOutsideScript && approval.path == path
                })
                .map_or(Decision::Open, file_decision);
            let (approval, action) = match decision {
                Decision::Approved(approval) => {
                    (Some(approval), "Accepted under a contract decision.")
                }
                Decision::Stale => (None, "Review the stale approval for this site."),
                Decision::Open => (
                    None,
                    "Remove the global write or approve the site in the contract with a reason.",
                ),
            };
            Window {
                id,
                cause: format!(
                    "Script {path} reached from {} can write a global",
                    load.page
                ),
                action,
                evidence: Vec::new(),
                file: Some(path.to_owned()),
                line: Some(line),
                approval,
                diagnosis: None,
            }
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

impl Model {
    /// The window of this contract, including its page load boundary.
    pub fn window(&self, id: &str) -> Option<&Window> {
        self.page_boundary
            .windows
            .get(id)
            .or_else(|| self.graph().windows().get(id))
    }

    /// The page load gaps of this contract.
    pub fn page_load_gaps(&self) -> &[CoverageGap] {
        &self.page_boundary.gaps
    }

    /// The page premise needed by a PASS of the window inventory.
    pub fn page_load_premise(&self) -> Option<crate::premises::UsedPremise> {
        self.page_boundary
            .uses_static_serving
            .then(|| crate::premises::UsedPremise {
                kind: crate::premises::PremiseKind::Declared(STATIC_SERVING),
                subject: "relative script URLs of scanned HTML pages".to_owned(),
            })
    }
}

#[cfg(test)]
#[test]
fn each_contract_reads_the_same_load_with_its_own_premise() {
    use crate::settings::{Producer, Settings};
    use archkeel_contract::{parse, ParsedContract};

    let mut facts = crate::edges::tests::golden().unwrap().facts;
    facts.adapter.name = facts.profile.as_str().to_owned();
    facts.page_loads = Some(vec![PageLoad {
        page: "src/index.html".to_owned(),
        source: "src/index.html".to_owned(),
        line: 1,
        url: Some("../boot.js".to_owned()),
        target: PageLoadTarget::File {
            path: "boot.js".to_owned(),
            outside_write: Some(2),
        },
    }]);
    let graph = Graph::recorded(
        &facts,
        Settings::default()
            .with_producer(Producer::Trusted)
            .with_door_rules(true),
    )
    .unwrap();
    let mut contract = serde_json::json!({
        "schema_version": "3.26.0", "components": [], "rules": []
    });
    let read = |value: &serde_json::Value| {
        let text = serde_json::to_vec(value).unwrap();
        let ParsedContract::Complete(parsed) = parse(&text).unwrap() else {
            panic!("expected a complete contract");
        };
        PageBoundary::read(&parsed, &graph)
    };
    let without = read(&contract);
    assert!(without.windows.is_empty());
    assert_eq!(without.gaps.len(), 1);
    contract["declarations"] = serde_json::json!({
        "premises": [{
            "id": "P-PAGES", "name": archkeel_contract::premise_word(STATIC_SERVING),
            "rationale": "Serve the page from its directory.", "provenance": ["README.md"]
        }]
    });
    let with = read(&contract);
    assert!(with.gaps.is_empty());
    assert_eq!(with.windows[&outside_script_id("boot.js")].line, Some(2));
    assert!(graph.windows().is_empty());
}
