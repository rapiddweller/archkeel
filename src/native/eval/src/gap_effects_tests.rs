// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The read set of each rule kind (AD-564).
//! The rules come from the contract of `F-architecture`, which holds a rule of each kind except
//! `complete_requires`. `reads` takes a module name, so no reply has to hold the modules.

use archkeel_contract::{head_of, Contract, Rule};
use archkeel_facts::data::GapEffect;
use archkeel_facts::envelope::{ExcludedSource, Facts};
use archkeel_facts::ids::{FactId, ModuleName};
use archkeel_facts::vocab::ResolutionDimension;
use archkeel_facts::{GapFact, Record, Section};
use serde_json::json;

use super::{reads, ReadSet};
use archkeel_model::{Model, Producer, Settings};

const NONE: ReadSet = ReadSet {
    edges: false,
    code: false,
    written_imports_only: false,
    layout: false,
};
const BOTH: ReadSet = ReadSet::BOTH;
const EDGES: ReadSet = ReadSet {
    edges: true,
    code: false,
    written_imports_only: false,
    layout: false,
};
const EXTERNAL: ReadSet = ReadSet {
    written_imports_only: true,
    ..EDGES
};
const CODE: ReadSet = ReadSet {
    edges: false,
    code: true,
    written_imports_only: false,
    layout: false,
};
/// The file and the place in the layout of the module: only a layout effect leaves it unknown.
const LAYOUT: ReadSet = ReadSet {
    edges: false,
    code: false,
    written_imports_only: false,
    layout: true,
};

/// The rules that the test adds to the rules of the fixture: one of the kinds that it does not hold.
fn added_rules() -> [serde_json::Value; 4] {
    [
        json!({"id": "MODULE-CYCLES", "kind": "no_component_cycles", "level": "module"}),
        json!({"id": "REQUIRES", "kind": "complete_requires"}),
        json!({"id": "DEP-APP-INDIRECT", "kind": "forbidden_dependency", "source": "shop.app",
            "target": "shop.store", "include_type_checking": true, "indirect": true}),
        json!({"id": "SELECTOR", "kind": "forbidden_construct", "source": "shop.app",
            "constructs": ["string_literal_compare"],
            "selector": {"receiver": "Order", "member": "id", "role": "read"}}),
    ]
}

pub(crate) fn contract() -> Result<Contract, Box<dyn std::error::Error>> {
    archkeel_contract::testing::architecture_fixture_contract(&added_rules())
}

/// The model of the reply whose first three files are the modules `APP`, `STORE` and `LOOSE`: the directory of a
/// component owns the files below it (v6), so each module needs a file below its directory. The path moves in
/// every record of the reply that names it.
pub(crate) fn model(contract: &Contract) -> Result<Model, Box<dyn std::error::Error>> {
    let facts = facts()?;
    let places = [
        (APP, "shop/app/orders.py"),
        (STORE, "shop/store/sqlite.py"),
        (LOOSE, "shop/loose.py"),
    ];
    let mut text = serde_json::to_string(&facts)?;
    for (file, (module, path)) in places.iter().enumerate() {
        for (old, new) in [
            (facts.files[file].rel_path.as_str(), *path),
            (facts.files[file].module.as_str(), *module),
        ] {
            text = text.replace(&serde_json::to_string(old)?, &serde_json::to_string(new)?);
        }
    }
    // One package `shop` holds the three modules, so no record of a package disagrees with its module.
    for old in ["shop.src.data", "shop.src.domain"] {
        text = text.replace(&serde_json::to_string(old)?, "\"shop\"");
    }
    model_of(contract, &serde_json::from_str(&text)?)
}

pub(crate) fn facts() -> Result<Facts, Box<dyn std::error::Error>> {
    Ok(crate::tests::reply_or_refusal(|_| {})?
        .reply()
        .facts
        .clone())
}

pub(crate) fn model_of(
    contract: &Contract,
    facts: &Facts,
) -> Result<Model, Box<dyn std::error::Error>> {
    let settings = Settings::new("shop".to_owned(), facts.profile.as_str().to_owned(), vec![])
        .with_producer(Producer::Trusted);
    let mut reply = crate::tests::reply_or_refusal(|_| {})?.reply().clone();
    reply.facts = facts.clone();
    let ingested = archkeel_store::ingest_typed(reply)?;
    let graph =
        crate::tests::derive_graph(&ingested, settings).map_err(|reason| reason.to_string())?;
    Model::of_directories(contract, graph, None).map_err(|refused| refused.1.to_string().into())
}

/// A module of the component `app`, a module of `store`, and a module that no component claims.
pub(crate) const APP: &str = "shop.app.orders";
pub(crate) const STORE: &str = "shop.store.sqlite";
const LOOSE: &str = "shop.loose";

/// What each rule reads of some module, of `APP`, of `STORE` and of `LOOSE`.
const ROWS: [(&str, [ReadSet; 4]); 16] = [
    // The root and the source are `shop`: each module below it.
    ("ROOT-LAYOUT", [LAYOUT; 4]),
    ("ASSIGNMENT-COMPLETE", [LAYOUT; 4]),
    ("LAYERS-MODEL", [NONE; 4]),
    // The sources are the modules of `app`, and a module without an owner.
    // Column 4 (`LOOSE`) is the fourth module. It had no owner in the flat contract and was a source of every rule;
    // in v6 the root directory owns it, so it is no source of a rule over `app` or `store`.
    ("DEP-APP-NO-RENDER", [EDGES, EDGES, NONE, NONE]),
    ("DEP-STORE-NO-APP", [EDGES, NONE, EDGES, NONE]),
    // A chain can run through any module, so an `indirect` rule reads the edges of each one
    // (AD-1085): `store` is no source here, and the direct rule above reads none of it.
    ("DEP-APP-INDIRECT", [EDGES; 4]),
    // A `target_symbol` reads the code of each module.
    ("DEP-STORE-NO-MONEY", [BOTH, CODE, BOTH, CODE]),
    ("EXTERNAL-COMPLETE", [EXTERNAL; 4]),
    // `shop.store` is an allowed source of `json`.
    ("EXTERNAL-JSON-STORE", [EXTERNAL, EXTERNAL, NONE, EXTERNAL]),
    ("STORE-PEERS-ISOLATED", [EDGES, NONE, EDGES, NONE]),
    ("REQUIRES", [BOTH; 4]),
    ("INTERFACE-BOUNDARY", [BOTH; 4]),
    ("COMPONENT-NO-CYCLES", [EDGES; 4]),
    ("MODULE-CYCLES", [EDGES; 4]),
    ("CONSTRUCT-NO-ASSERT", [BOTH; 4]),
    // The source of the rule is `shop.app`, and a selector reads the bindings of each module.
    ("SELECTOR", [BOTH; 4]),
];

#[test]
fn each_rule_kind_reads_the_facts_that_its_row_states() -> Result<(), Box<dyn std::error::Error>> {
    let contract = contract()?;
    let model = model(&contract)?;
    let rule = |id: &str| -> Option<&Rule> {
        let rules = contract.rules().iter();
        rules
            .into_iter()
            .find(|rule| head_of(rule).id().as_text() == id)
    };
    for (id, expected) in ROWS {
        let rule = rule(id).ok_or(id)?;
        let found =
            [None, Some(APP), Some(STORE), Some(LOOSE)].map(|module| reads(&model, rule, module));
        assert_eq!(found, expected, "{id}");
    }
    // A source that selects no module of the name reads nothing of it.
    let construct = rule("SELECTOR").ok_or("SELECTOR")?;
    assert_eq!(reads(&model, construct, Some("other.loose")), BOTH);
    let plain = rule("CONSTRUCT-NO-ASSERT").ok_or("CONSTRUCT-NO-ASSERT")?;
    assert_eq!(reads(&model, plain, Some("other.loose")), NONE);
    let complete = rule("EXTERNAL-COMPLETE").ok_or("EXTERNAL-COMPLETE")?;
    assert_eq!(reads(&model, complete, Some("other.loose")), NONE);
    // A module outside the root and the source is no file that the layout rules read.
    for id in ["ROOT-LAYOUT", "ASSIGNMENT-COMPLETE"] {
        let layout = rule(id).ok_or(id)?;
        assert_eq!(reads(&model, layout, Some("other.loose")), NONE, "{id}");
    }
    // A pair gap between any two modules can hide a link of a chain.
    let pair_reads = |id: &str| -> Result<_, Box<dyn std::error::Error>> {
        let rule = rule(id).ok_or(id)?;
        Ok(crate::pair_reads::reads(rule, &model))
    };
    assert_eq!(
        pair_reads("DEP-APP-INDIRECT")?,
        crate::pair_reads::Reads::Every
    );
    assert!(matches!(
        pair_reads("DEP-APP-NO-RENDER")?,
        crate::pair_reads::Reads::Sides(_)
    ));
    // An exact allowed source of a forbidden dependency is no source.
    let sqlite = rule("DEP-APP-NO-STORE-SQLITE").ok_or("DEP-APP-NO-STORE-SQLITE")?;
    assert_eq!(reads(&model, sqlite, Some("shop.app.maintenance")), NONE);
    assert_eq!(reads(&model, sqlite, Some(APP)), EDGES);

    let isolation = rule("STORE-PEERS-ISOLATED").ok_or("STORE-PEERS-ISOLATED")?;
    let mut reply = facts()?;
    reply.excluded_sources.push(ExcludedSource {
        path: "shop/app/test_orders.py".to_owned(),
        module: Some(ModuleName::new("shop.app.test_orders")),
    });
    assert!(!super::reads_excluded_sources(
        &model_of(&contract, &reply)?,
        isolation
    ));
    reply.excluded_sources[0].module = None;
    assert!(super::reads_excluded_sources(
        &model_of(&contract, &reply)?,
        isolation
    ));
    Ok(())
}

/// AD-1560: an unresolved import that no gap names releases a rule that reads only files, and no
/// other cause of the scope state does: a rule that selects no module, or an unknown Git head,
/// still holds it (the review of #2250).
#[test]
fn unresolved_imports_release_a_file_rule_and_no_other_cause_does(
) -> Result<(), Box<dyn std::error::Error>> {
    // The shop part has its own contract: the whole fixture names `tests.support.orders`, which lies
    // outside the namespace `shop`, and that cause would hold every file rule on its own.
    let contract = archkeel_contract::testing::architecture_shop_contract(&added_rules())?;
    let decide =
        |git_head: &str, id: &str| -> Result<Result<(), String>, Box<dyn std::error::Error>> {
            let mut source = facts()?;
            let site = source
                .imports
                .iter_mut()
                .find(|site| matches!(site, archkeel_facts::envelope::Target::Local { .. }))
                .ok_or("local import")?;
            let archkeel_facts::envelope::Target::Local {
                import_id, module, ..
            } = site
            else {
                return Err("local import".into());
            };
            *site = archkeel_facts::envelope::Target::Unresolved {
                import_id: import_id.clone(),
                specifier: module.as_str().to_owned(),
                reason: "Unresolved module: ./gone".to_owned(),
            };
            let mut value = serde_json::to_value(&source)?;
            value["runtime"] = json!({"name": "rust", "version": "1.97.0", "required": ">=1.97",
                "requirement_state": "declared"});
            value["source"]["git_head"] = json!(git_head);
            let facts: Facts = serde_json::from_value(value)?;
            let model = model_of(&contract, &facts)?;
            let rule = contract
                .rules()
                .iter()
                .find(|rule| head_of(rule).id().as_text() == id)
                .ok_or(id)?;
            Ok(crate::scope_order::rule_causes(&model, rule, false)
                .first()
                .map_or(Ok(()), |reason| Err(reason.to_string())))
        };
    // The golden contract has a rule that selects no module of the reply: another cause of the
    // state. A file rule is released from the unresolved import only, so that cause stays.
    for id in ["ROOT-LAYOUT", "ASSIGNMENT-COMPLETE"] {
        let other = decide("a", id)?.err().ok_or(id)?;
        assert!(other.contains("selects no module"), "{id}: {other}");
        let git = decide("unknown", id)?.err().ok_or(id)?;
        assert!(!git.contains("not resolved") && git != other, "{id}: {git}");
    }
    // The rules that read an edge keep the unresolved import as their cause.
    let held = decide("a", "REQUIRES")?;
    assert!(held.is_err_and(|text| text.contains("not resolved")));
    Ok(())
}

fn check_effect_scope(model: &Model, disjoint: bool) {
    let outside = super::outside_effects(model, false);
    assert_eq!(outside.contains("WINDOW-effect"), disjoint);
    assert!(super::outside_effects(model, true).is_empty());
    assert_eq!(super::every(model, &outside).is_some(), !disjoint);
}

#[test]
fn only_a_window_that_can_change_the_selected_edges_links_the_rule() -> Result<(), String> {
    let source = "shop.src.data.local_x2e_ts";
    let unrelated = "shop.src.domain.order_x2e_ts";
    let contract = crate::tests::contract(|contract| {
        contract[0].1["contract_mode"] = json!("structural");
        contract[0].1["rules"] = json!([{
            "id": "DEP",
            "kind": "forbidden_dependency",
            "source": source,
            "target": "shop.src.presentation.page_x2e_ts",
            "include_type_checking": true,
            "rationale": "Keep these modules independent.",
            "provenance": ["test"],
            "decided_by": "architect",
        }]);
    })
    .ok_or("dependency contract")?;
    let linked = crate::tests::reply_or_refusal(|_| {})?;
    for (effect, runtime_hazard, is_linked) in [
        (GapEffect::EveryModule, true, true),
        (GapEffect::EveryModule, false, false),
        (
            GapEffect::Edges {
                sources: vec![ModuleName::new(unrelated)],
            },
            true,
            false,
        ),
    ] {
        let mut reply = linked.reply().clone();
        let file = reply
            .facts
            .files
            .iter()
            .find(|file| file.module.as_str() == source)
            .ok_or("the selected module")?;
        let mut gap = GapFact::resolution("a runtime effect", source);
        let GapFact::SourceResolutionGap(data) = &mut gap else {
            return Err("resolution gap".to_owned());
        };
        data.resolution_dimension = Some(ResolutionDimension::Imports);
        data.runtime_hazard = runtime_hazard;
        data.effect = Some(effect);
        let mut record = Record::unknown(
            FactId::new("WINDOW-effect"),
            "runtime effect",
            None,
            source,
            gap,
        );
        record.evidence_ids.push(file.evidence_id.clone());
        reply.facts.coverage.full_scope = false;
        reply.facts.coverage.gaps.push(record.clone());
        for section in &mut reply.facts.sections {
            if let Section::Unknowns(records) = section {
                records.push(record.clone());
            }
        }
        let ingested = archkeel_store::ingest_typed(reply)?;
        let model = crate::tests::derive_model(
            &contract,
            &ingested,
            crate::tests::shop_settings().with_door_rules(true),
        )
        .map_err(|why| why.to_string())?;
        let outcome = crate::evaluate(&model, None)
            .into_iter()
            .next()
            .ok_or("dependency outcome")?;
        let expected_windows = if is_linked {
            &["WINDOW-effect"][..]
        } else {
            &[]
        };
        assert_eq!(
            outcome.result().conformity(),
            if runtime_hazard {
                crate::Conformity::Pass
            } else {
                crate::Conformity::Unknown
            },
            "{:?}",
            outcome.result().holds()
        );
        assert_eq!(outcome.result().windows(), expected_windows);
        assert_eq!(model.window("WINDOW-effect").is_some(), runtime_hazard);
        check_effect_scope(&model, runtime_hazard && !is_linked);
        if !runtime_hazard {
            assert!(outcome.result().holds().iter().any(|reason| matches!(
                reason,
                archkeel_model::Reason::NotComplete(archkeel_model::Cause::ScopedGaps(scoped))
                    if scoped.ids() == ["WINDOW-effect"]
            )));
        }
    }
    Ok(())
}

#[test]
fn a_linked_approval_cannot_apply_to_a_neighbor_or_two_copies() -> Result<(), String> {
    use archkeel_facts::data::{OperationAnchor, RuntimeSite, RuntimeSiteKind};
    use archkeel_facts::identity::sha256_hex;
    use archkeel_model::Model;

    let linked = crate::tests::reply_or_refusal(|_| {})?;
    let mut reply = linked.reply().clone();
    let file = reply.facts.files.first().ok_or("source file")?;
    let source = file.module.as_str();
    let path = file.rel_path.as_str();
    let operation = "load(plugin)";
    let anchor = OperationAnchor::of("", operation).ok_or("operation anchor")?;
    let site = RuntimeSite::exact(path, "", anchor, operation).ok_or("operation site")?;
    let mut approval = json!({
        "id": "APPROVAL", "premise_id": "P", "window_kind": "typescript_runtime",
        "site": {"path": path, "caller": "", "witness": site.witness},
        "decided_by": "architect", "authored_by": "agent", "approved_by": "Reviewer",
        "rationale": "Review this exact operation."
    });
    approval.sort_all_objects();
    approval["entry_digest"] = json!(sha256_hex(
        &serde_json::to_vec(&approval).map_err(|why| why.to_string())?
    ));
    let contract = crate::tests::contract(|contract| {
        contract[0].1["rules"] = json!([]);
        contract[0].1["declarations"] = json!({"window_patterns": [approval]});
    })
    .ok_or("approval contract")?;
    let record = |id, site| -> Result<_, String> {
        let mut gap = GapFact::resolution("a runtime effect", source);
        let GapFact::SourceResolutionGap(data) = &mut gap else {
            return Err("resolution gap".to_owned());
        };
        data.resolution_dimension = Some(ResolutionDimension::Imports);
        data.runtime_hazard = true;
        data.runtime_site_kind = Some(RuntimeSiteKind::TypescriptRuntime);
        data.runtime_site = Some(site);
        let mut record = Record::unknown(FactId::new(id), "runtime effect", None, source, gap);
        record.evidence_ids.push(file.evidence_id.clone());
        Ok(record)
    };
    let other = "load(other)";
    let neighbor = RuntimeSite::exact(
        path,
        "",
        OperationAnchor::of("", other).ok_or("neighbor anchor")?,
        other,
    )
    .ok_or("neighbor site")?;
    let first = record("WINDOW-first", site.clone())?;
    let adjacent = record("WINDOW-neighbor", neighbor)?;
    let copy = record("WINDOW-copy", site)?;
    reply.facts.coverage.full_scope = false;
    for duplicate in [false, true] {
        let mut observed = vec![first.clone(), adjacent.clone()];
        observed.extend(duplicate.then(|| copy.clone()));
        reply.facts.coverage.gaps.clone_from(&observed);
        for section in &mut reply.facts.sections {
            if let Section::Unknowns(records) = section {
                records.clone_from(&observed);
            }
        }
        let ingested = archkeel_store::ingest_typed(reply.clone())?;
        let graph = crate::tests::derive_graph(
            &ingested,
            crate::tests::shop_settings().with_door_rules(true),
        )
        .map_err(|why| why.to_string())?;
        let model = Model::of_directories(&contract, graph, None)
            .map_err(|refused| refused.1.to_string())?;
        let rule = archkeel_contract::fixed_runtime_load::FixedRuntimeLoadRule::Standalone;
        let held = archkeel_model::Reason::from(archkeel_model::Cause::Receipt(
            "a separate input was excluded",
        ));
        let rows = crate::evaluate_verification(crate::VerificationRequest {
            model: Ok(&model),
            tree_hold: None,
            test_scope: Some(&held),
            uml: None,
            fixed: Some(&rule),
            window_reviews: None,
        });
        let approval = rows.approvals(&model).ok_or("approval decisions")?;
        check_neighbor_and_copies(approval, duplicate);
        let (inventory, _) = rows.builtins.ok_or("window inventory")?;
        assert_eq!(inventory.result.conformity(), crate::Conformity::Fail);
        assert!(inventory
            .violations()
            .any(|window| window.id == "WINDOW-neighbor"));
        assert!(inventory.result.holds().contains(&held));
        assert!(!inventory.complete);
    }
    Ok(())
}

fn check_neighbor_and_copies(approval: &crate::WindowApprovals, duplicate: bool) {
    assert!(approval.get("WINDOW-first").is_none());
    if !duplicate {
        assert_eq!(
            approval.rejected("WINDOW-first")[0].reason,
            crate::ApprovalRejection::HumanAuthorizationMissing
        );
    }
    assert!(approval.get("WINDOW-neighbor").is_none());
    assert!(approval.rejected("WINDOW-neighbor").is_empty());
    if duplicate {
        for id in ["WINDOW-first", "WINDOW-copy"] {
            assert!(approval.get(id).is_none());
            assert_eq!(
                approval.rejected(id)[0].reason,
                crate::ApprovalRejection::AmbiguousOperation
            );
        }
    }
}

#[test]
fn global_reads_hold_the_scan_but_not_written_imports() -> Result<(), Box<dyn std::error::Error>> {
    let contract = contract()?;
    let model = model(&contract)?;
    let complete = contract
        .rules()
        .iter()
        .find(|r| head_of(r).id().as_text() == "EXTERNAL-COMPLETE")
        .ok_or("missing rule")?;
    let effect = archkeel_facts::data::GapEffect::GlobalRead;
    assert!(super::met(&effect, super::Scope::Rule(&model, complete)).is_empty());
    let sites = [("b", &effect), ("a", &effect), ("b", &effect)];
    let all = super::scoped_iter(sites.into_iter(), super::Scope::All).ok_or("lost global read")?;
    assert_eq!(all.ids(), &["b", "a"]);
    assert_eq!(all.doubts(), &[archkeel_model::Doubt::GlobalRead]);
    Ok(())
}
