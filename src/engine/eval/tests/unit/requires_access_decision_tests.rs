// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::uses_tests::{eval_python_requires, push_python_provider_symbols, push_ref_edge};
use crate::decide::AccessVerdict;
use crate::evidence_scope_tests::add_import;
use archkeel_facts::envelope::{Reply, Target};
use archkeel_facts::ids::{EvidenceId, FactId, ModuleName};
use archkeel_facts::sections::Section;
use archkeel_facts::vocab::Status;
use serde_json::json;

fn add_ping_import(reply: &mut Reply) {
    add_import(
        reply,
        "IMP-1",
        "EVD-IMP-1",
        "app/consumer/__init__.py",
        "app.consumer",
        "app.provider",
        "app",
        Target::Local {
            import_id: FactId::new("IMP-1"),
            module: ModuleName::new("app.provider"),
            file: "app/provider/__init__.py".to_owned(),
            runtime_file: None,
            declaration_file: None,
        },
    );
    if let Some(Section::Imports(list)) = reply
        .facts
        .sections
        .iter_mut()
        .find(|s| matches!(s, Section::Imports(_)))
    {
        if let Some(archkeel_facts::sections::ImportFact::Import(d)) =
            list.last_mut().map(|r| &mut r.data)
        {
            d.symbol = Some("ping".to_owned());
            d.symbols_known = true;
            d.reexport_chain = Some(vec!["app.provider.ping".to_owned()]);
        }
    }
}

#[test]
fn emits_covered_access_decision_with_declaration_and_granted_operation() {
    let reqs = json!([{
        "component": "provider",
        "rationale": "Call ping.",
        "through": ["api.ping"]
    }]);
    let outcomes = eval_python_requires(reqs, |reply| {
        add_ping_import(reply);
        push_python_provider_symbols(reply);
        push_ref_edge(reply, "REF-unres", None, Status::Unresolved);
    });
    let req = outcomes.iter().find(|o| o.rule() == "REQ");
    let decisions = req.map_or(&[][..], |o| o.access_decisions());
    let covered: Vec<_> = decisions
        .iter()
        .filter(|d| d.verdict == AccessVerdict::Covered)
        .collect();
    assert!(!covered.is_empty());
    assert!(covered.iter().all(|d| {
        d.contract_declaration.as_deref() == Some("component:consumer#requires.provider")
            && d.granted_operation.as_deref() == Some("api.ping")
    }));
}

#[test]
fn an_unresolved_member_holds_the_rule_and_only_shared_import_evidence() {
    let reqs = json!([{
        "component": "provider",
        "rationale": "Read Order.total.",
        "through": ["api.ping"],
        "uses": [{"type": "Order", "members": ["total"]}]
    }]);
    for (reference_evidence, expected_import) in [
        ("EVD-FILE-c", AccessVerdict::Covered),
        ("EVD-IMP-1", AccessVerdict::Undecided),
    ] {
        let outcomes = eval_python_requires(reqs.clone(), |reply| {
            add_ping_import(reply);
            push_python_provider_symbols(reply);
            push_ref_edge(reply, "REF-unres", None, Status::Unresolved);
            let reference = reply
                .facts
                .sections
                .iter_mut()
                .find_map(|section| match section {
                    Section::References(rows) => rows.last_mut(),
                    _ => None,
                })
                .expect("reference");
            reference.evidence_ids = vec![EvidenceId::new(reference_evidence)];
        });
        assert_eq!(crate::tree_tests::verdict(&outcomes, "REQ").0, "UNKNOWN");
        let decisions = outcomes
            .iter()
            .find(|o| o.rule() == "REQ")
            .expect("rule")
            .access_decisions();
        let import = decisions
            .iter()
            .find(|d| d.fact_id.as_deref() == Some("IMP-1"))
            .expect("import");
        assert_eq!(import.verdict, expected_import);
        assert_eq!(
            (&*import.source_component, &*import.target_component),
            ("consumer", "provider")
        );
        let reference = decisions
            .iter()
            .find(|d| d.fact_id.as_deref() == Some("REF-unres"))
            .expect("reference");
        assert_eq!(reference.verdict, AccessVerdict::Undecided);
        assert_eq!(reference.source_component, "consumer");
        assert!(reference.target_component.is_empty());
        assert_eq!(reference.evidence, [reference_evidence]);
    }
}
