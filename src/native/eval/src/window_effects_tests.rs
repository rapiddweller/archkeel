// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule;
use archkeel_facts::ids::{FactId, ModuleName};
use archkeel_facts::vocab::ResolutionDimension;
use archkeel_facts::{envelope::Reply, GapFact, Record, Section};
use serde_json::{json, Value};

use archkeel_model::{Cause, Model, Producer, Reason, Settings};

const PAGE: &str = "shop.src.presentation.page_x2e_ts";
const ORDER: &str = "shop.src.domain.order_x2e_ts";
const EXECUTION: &str = "UNKNOWN-0000000000000000";

#[test]
fn an_execution_pair_with_an_unseen_target_holds_edges_but_not_layout_or_assignment(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut reply = empty_reply(|_| {})?;
    add_execution(&mut reply, EXECUTION, (PAGE, "shop.unseen"), PAGE, true)?;
    let ingested = archkeel_store::ingest_typed(reply)?;
    let contract = crate::tests::contract(|_| {}).ok_or("complete contract")?;
    let settings = crate::gap_scope_tests::rooted().with_door_rules(true);
    let model = crate::tests::derive_model(&contract, &ingested, settings)
        .map_err(|why| why.to_string())?;
    let [gap] = model.pairs() else {
        return Err("one execution pair".into());
    };
    assert!(gap.execution() && !gap.observed());
    let outcomes = crate::evaluate(&model, None);
    for (id, verdict) in [
        ("LAYOUT", crate::Conformity::Pass),
        ("ASSIGNMENT", crate::Conformity::Pass),
        ("REQUIRES", crate::Conformity::Unknown),
    ] {
        let result = outcomes
            .iter()
            .find(|row| row.rule() == id)
            .unwrap()
            .result();
        assert_eq!(result.conformity(), verdict, "{id}: {:?}", result.holds());
        assert_eq!(
            result.holds().iter().any(|reason| matches!(reason,
                Reason::NotComplete(Cause::PairGaps(pairs)) if pairs.ids().iter().flatten().any(|id| id == EXECUTION)
            )),
            id == "REQUIRES",
        );
    }
    Ok(())
}

fn empty_reply(change: impl FnOnce(&mut Value)) -> Result<Reply, String> {
    let mut reply = crate::tests::reply_or_refusal(change)?.reply().clone();
    reply.facts.imports.clear();
    reply.facts.coverage.gaps.clear();
    reply.facts.coverage.full_scope = false;
    for section in &mut reply.facts.sections {
        if let Section::Imports(records) = section {
            records.clear();
        }
    }
    Ok(reply)
}

fn add_execution(
    reply: &mut Reply,
    id: &str,
    (source, target): (&str, &str),
    witness: &str,
    no_name_route: bool,
) -> Result<(), &'static str> {
    let mut gap = GapFact::collection("possible execution", target);
    let GapFact::CollectionGap(data) = &mut gap else {
        return Err("collection gap");
    };
    data.source_module = Some(ModuleName::new(source));
    data.dispatch = true;
    data.no_name_route = no_name_route;
    data.resolution_dimension = Some(ResolutionDimension::RuntimeEffects);
    let file = reply
        .facts
        .files
        .iter()
        .find(|file| file.module.as_str() == witness)
        .ok_or("execution site file")?;
    data.file = Some(file.rel_path.clone());
    let mut record = Record::unknown(FactId::new(id), "possible execution", None, source, gap);
    record.evidence_ids.push(file.evidence_id.clone());
    reply.facts.coverage.gaps.push(record.clone());
    for section in &mut reply.facts.sections {
        if let Section::Unknowns(records) = section {
            records.push(record.clone());
        }
    }
    Ok(())
}

#[test]
fn a_cycle_rule_reads_windows_on_a_possible_return_path() -> Result<(), Box<dyn std::error::Error>>
{
    let mut reply = empty_reply(|_| {})?;
    let contract = crate::tests::contract(|nodes| {
        nodes[0].1["contract_mode"] = json!("structural");
        nodes[0].1["rules"] = json!([{
            "id": "CYCLES", "kind": "no_component_cycles", "level": "module",
            "rationale": "Disallow a return path.", "provenance": ["p"], "decided_by": "architect"
        }]);
    })
    .ok_or("complete contract")?;
    for (index, (source, target)) in [(PAGE, ORDER), (ORDER, PAGE)].into_iter().enumerate() {
        add_execution(
            &mut reply,
            &format!("UNKNOWN-{index:016x}"),
            (source, target),
            source,
            true,
        )?;
        let settings = Settings::new(
            "shop".to_owned(),
            reply.facts.profile.as_str().to_owned(),
            vec![],
        )
        .with_producer(Producer::Trusted)
        .with_door_rules(true);
        let ingested = archkeel_store::ingest_typed(reply.clone())?;
        let graph =
            crate::tests::derive_graph(&ingested, settings).map_err(|reason| reason.to_string())?;
        assert!(graph.imports().is_empty());
        let model = Model::of_directories(&contract, graph, None)
            .map_err(|refused| refused.1.to_string())?;
        let outcomes = crate::evaluate(&model, None);
        assert_eq!(model.graph().windows().len(), index + 1);
        let result = outcomes[0].result();
        assert_eq!(result.windows().len(), 2 * index);
        assert_eq!(
            result.holds().iter().any(|reason| matches!(reason,
                Reason::NotComplete(Cause::ScopedGaps(scope))
                    if scope.ids() == result.windows()
                        && scope.doubts() == [archkeel_model::Doubt::RuntimeEffect]
            )),
            index == 1
        );
    }
    Ok(())
}

#[test]
fn an_execution_pair_holds_coverage_even_with_a_published_port(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut reply = empty_reply(|reply| {
        crate::gap_scope_tests::dropping(reply);
        reply["facts"]["capabilities"]["resolution_features"] = json!(["rust-item-routes-v2"]);
        reply["facts"]["validation"]["registered"][0]["optional_features"] =
            json!(["rust-item-routes-v2"]);
        reply["facts"]["validation"]["interface"]["feature"] = json!("rust-item-routes-v2");
    })?;
    let settings = crate::gap_scope_tests::dropping_settings().with_door_rules(true);
    add_execution(&mut reply, EXECUTION, (PAGE, ORDER), ORDER, true)?;
    let ingested = archkeel_store::ingest_typed(reply)?;
    // AD-2260: publication and a grant do not approve a window or establish its effect.
    for (public, through) in [
        (json!([ORDER]), json!([ORDER])),
        (json!([]), json!([ORDER])),
        (json!([ORDER]), json!([])),
    ] {
        execution_pair_holds_coverage(&ingested, &settings, public, through)?;
    }
    Ok(())
}

// The REQUIRES and LAYOUT rules alone, with the given publication and grant.
fn execution_contract(public: Value, through: Value) -> Option<archkeel_contract::Contract> {
    crate::tests::contract(|contract| {
        contract[0].1["rules"]
            .as_array_mut()
            .unwrap()
            .retain(|rule| rule["id"] == "REQUIRES" || rule["id"] == "LAYOUT");
        // Publication is the `modules` of `domain`; the grant of `presentation` names modules of it. An empty
        // list is no v6 list: no publication is a module that nothing uses, and no grant names no module.
        contract[1].1["modules"] = if public == json!([]) {
            json!(["shop.src.domain.unpublished"])
        } else {
            public
        };
        let mut grant = json!({"component": "domain", "rationale": "Use it.", "through": []});
        if through != json!([]) {
            grant["modules"] = through;
        }
        contract[3].1["requires"] = json!([grant]);
    })
}

fn execution_pair_holds_coverage(
    ingested: &archkeel_store::Ingested,
    settings: &Settings,
    public: Value,
    through: Value,
) -> Result<(), Box<dyn std::error::Error>> {
    let contract = execution_contract(public, through).ok_or("complete contract")?;
    let graph =
        crate::tests::derive_graph(ingested, settings.clone()).map_err(|why| why.to_string())?;
    assert!(graph.windows().contains_key(EXECUTION));
    let model =
        Model::of_directories(&contract, graph, None).map_err(|refused| refused.1.to_string())?;
    let [gap] = model.pairs() else {
        return Err("one observed execution pair".into());
    };
    assert!(gap.observed() && gap.execution());
    assert!(gap.no_name_route());
    assert!(!crate::requires::pair_dropped(&model, gap));
    let rows = crate::evaluate_verification(crate::VerificationRequest {
        model: Ok(&model),
        tree_hold: None,
        test_scope: None,
        uml: None,
        fixed: Some(&FixedRuntimeLoadRule::Standalone),
        window_reviews: None,
    });
    let named_checks = Default::default();
    let evaluated = crate::decide_run(crate::RunDecisionRequest {
        rows,
        model: Ok(&model),
        contract_gap: false,
        named_checks: &named_checks,
        test_scope: None,
    })
    .map_err(|gap| format!("{gap:?}"))?;
    check_execution_outcome(evaluated.rows(), evaluated.run());
    Ok(())
}

// True when a hold names the execution window as an open pair gap.
fn holds_window(holds: &[Reason]) -> bool {
    holds.iter().any(|reason| match reason {
        Reason::NotComplete(Cause::PairGaps(pairs)) => {
            pairs.ids().iter().flatten().any(|id| id == EXECUTION)
        }
        _ => false,
    })
}

// AD-2260: the open execution window keeps REQUIRES unknown and fails the inventory.
fn check_execution_outcome(rows: &crate::run::RunRows<'_>, run: &crate::run::RunOutcome) {
    assert!(
        holds_window(run.scope_holds().0),
        "{:?}",
        run.scope_holds().0
    );
    assert!(matches!(run.scope(), crate::RunScope::Open(_)));
    assert_eq!(run.status(), crate::Conformity::Fail);
    let outcomes = &rows.rules[0].1;
    let requires = outcomes
        .iter()
        .find(|row| row.rule() == "REQUIRES")
        .unwrap()
        .result();
    assert!(holds_window(requires.holds()));
    assert_eq!(requires.conformity(), crate::Conformity::Unknown);
    assert_eq!(requires.windows(), &[EXECUTION]);
    let layout = outcomes
        .iter()
        .find(|row| row.rule() == "LAYOUT")
        .unwrap()
        .result();
    assert!(layout.holds().is_empty(), "{:?}", layout.holds());
    assert!(layout.windows().is_empty());
    assert_eq!(layout.conformity(), crate::Conformity::Pass);
    let (inventory, _) = rows.builtins.as_ref().unwrap();
    assert_eq!(inventory.result.conformity(), crate::Conformity::Fail);
    assert_eq!(inventory.findings.as_ref().unwrap().len(), 1);
    assert_eq!(
        inventory
            .violations()
            .map(|window| window.id.as_str())
            .collect::<Vec<_>>(),
        [EXECUTION]
    );
}
