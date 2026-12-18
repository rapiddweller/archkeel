// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};

use super::*;
use crate::survey::targets::tests::survey_of;
use archkeel_facts::nested::{NavigationBinding, NavigationTrust};
use archkeel_facts::request::{PythonPhase, PythonRequest, PythonSettings, Scope, SourceInput};
use archkeel_facts::{CallFact, Section};
use archkeel_source::test_tree::Tree;

thread_local! {
    static CAPTURE: Cell<bool> = const { Cell::new(false) };
    static CAPTURED: RefCell<Vec<SourceCallCandidate>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn maybe_record(candidates: &[SourceCallCandidate]) {
    if CAPTURE.with(Cell::get) {
        CAPTURED.with(|cell| *cell.borrow_mut() = candidates.to_vec());
    }
}

#[test]
fn ty_navigation_resolves_attribute_and_receiver_calls() {
    let tree = Tree::new(&[
        ("src/pkg/__init__.py", ""),
        (
            "src/pkg/svc.py",
            "class Helper:\n    def assist(self): pass\n\nclass Service:\n    def __init__(self):\n        self.helper = Helper()\n    def run(self):\n        self.helper.assist()\n",
        ),
        (
            "src/pkg/app.py",
            "from pkg.svc import Service\n\ndef entry(svc: Service):\n    svc.run()\n",
        ),
    ]);
    let found = survey_of(&tree, &["src"], "pkg", true);
    let ty_targets: Vec<_> = found
        .source_call_candidates
        .iter()
        .filter(|c| {
            matches!(
                &c.binding,
                NavigationBinding::Analyzer { producer } if producer == PRODUCER
            )
        })
        .map(|c| (c.expression.as_str(), c.target.as_str(), c.trust))
        .collect();
    assert!(
        ty_targets.contains(&(
            "self.helper.assist",
            "pkg.svc.Helper.assist",
            NavigationTrust::Linked
        )),
        "expected self.helper.assist -> pkg.svc.Helper.assist, got {ty_targets:?}"
    );
    assert!(
        ty_targets.contains(&("svc.run", "pkg.svc.Service.run", NavigationTrust::Linked)),
        "expected svc.run -> pkg.svc.Service.run, got {ty_targets:?}"
    );
}

#[test]
#[ignore = "manual Lane T audit helper; run with LANE_T_REPO and LANE_T_OUT"]
fn lane_t_audit_repo() {
    let repo = std::env::var("LANE_T_REPO").expect("LANE_T_REPO");
    let out = std::env::var("LANE_T_OUT").expect("LANE_T_OUT");
    let roots: Vec<String> = std::env::var("LANE_T_ROOTS")
        .expect("LANE_T_ROOTS")
        .split(',')
        .map(str::to_owned)
        .collect();
    let namespace = std::env::var("LANE_T_NAMESPACE").unwrap_or_default();
    let exclude_tests = std::env::var("LANE_T_EXCLUDE_TESTS").as_deref() == Ok("1");
    let code_index = std::env::var("LANE_T_CODE_INDEX").as_deref() == Ok("1");

    let request = PythonRequest {
        protocol_version: archkeel_facts::protocol::Version::V19,
        source: SourceInput {
            root: repo,
            git_head: "a".repeat(40),
            dirty: archkeel_facts::envelope::Dirty::Known(false),
        },
        scope: Scope {
            roots,
            namespace,
            exclude_test_sources: Some(exclude_tests),
        },
        resolver: PythonSettings {
            code_index,
            phase: PythonPhase::Imports,
            import_roots_ambiguous: false,
            python: None,
            interpreter: None,
        },
    };

    CAPTURE.with(|c| c.set(true));
    let (reply, state) =
        crate::typed_reply_with_navigation(&request, true, &[], Some("pyproject.toml")).unwrap();
    CAPTURE.with(|c| c.set(false));
    let ty_raw = CAPTURED.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
    crate::claims::check(&reply.facts).expect("claims check passes");
    let payload = build_audit_json(&reply, state, &ty_raw);
    std::fs::write(out, serde_json::to_string_pretty(&payload).unwrap()).unwrap();
}

fn build_audit_json(
    reply: &archkeel_facts::envelope::Reply,
    state: archkeel_facts::envelope::CollectionState,
    ty_raw: &[SourceCallCandidate],
) -> serde_json::Value {
    let ev_map: HashMap<&str, &Evidence> = reply
        .facts
        .evidence
        .iter()
        .map(|e| (e.id.as_str(), e))
        .collect();
    let mut calls = Vec::new();
    for r in reply
        .facts
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Calls(rows) => Some(rows),
            _ => None,
        })
        .flatten()
    {
        let CallFact::Calls(data) = r.payload() else {
            continue;
        };
        let ev = r
            .evidence_ids
            .first()
            .and_then(|id| ev_map.get(id.as_str()));
        calls.push(serde_json::json!({
            "call_id": r.fact_id().as_str(),
            "expression": data.expression,
            "status": format!("{:?}", data.status),
            "targets": data.targets,
            "source_definition_id": format!("{:?}", data.source_definition_id),
            "file": ev.map(|e| e.file.as_str()),
            "line": ev.map(|e| e.line),
            "col": ev.map(|e| e.column),
        }));
    }

    let fmt_cand = |c: &SourceCallCandidate| {
        let cev = ev_map.get(c.call_evidence.as_str());
        let tev = ev_map.get(c.declaration_evidence.as_str());
        let kind = match &c.binding {
            NavigationBinding::Module => "module",
            NavigationBinding::Import { .. } => "import",
            NavigationBinding::StarExport { .. } => "star_export",
            NavigationBinding::Constructed { .. } => "constructed",
            NavigationBinding::Receiver { .. } => "receiver",
            NavigationBinding::Analyzer { .. } => "analyzer",
        };
        serde_json::json!({
            "call_id": c.call_id.as_str(),
            "call_file": cev.map(|e| e.file.as_str()),
            "call_line": cev.map(|e| e.line),
            "call_col": cev.map(|e| e.column),
            "expression": c.expression,
            "target_file": tev.map(|e| e.file.as_str()),
            "target_line": tev.map(|e| e.line),
            "target_qualified": c.target,
            "binding_kind": kind,
        })
    };

    let mut old_only = Vec::new();
    let mut merged = Vec::new();
    for c in &reply.facts.source_call_candidates {
        let row = fmt_cand(c);
        if !matches!(c.binding, NavigationBinding::Analyzer { .. }) {
            old_only.push(row.clone());
        }
        merged.push(row);
    }
    let ty_all: Vec<_> = ty_raw.iter().map(fmt_cand).collect();
    let mut direct = BTreeMap::new();
    for (cid, did, _) in reply.facts.direct_calls.iter().flatten() {
        direct.insert(cid.as_str(), did.as_str());
    }

    serde_json::json!({
        "source_call_coverage": format!("{state:?}"),
        "calls_count": calls.len(),
        "direct_calls_count": direct.len(),
        "old_candidates_count": old_only.len(),
        "ty_raw_candidates_count": ty_all.len(),
        "merged_candidates_count": merged.len(),
        "calls": calls,
        "old_candidates": old_only,
        "ty_raw_candidates": ty_all,
        "merged_candidates": merged,
    })
}
