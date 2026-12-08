// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The S1 rule kinds over the frozen H-typescript reply (AD-343) and its contract.

use std::io::{Read, Write};

use crate::{Decision, Verdict};
use archkeel_contract::testing::{shop_rule, shop_with, tree};
use archkeel_contract::Contract;
use archkeel_model::{Cause, Incomplete, Model, Producer, Reason, Settings, Unsupported};
use flate2::read::GzDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde_json::{json, Value};

use crate::{evaluate, Outcome, Violation};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn read_json(path: &str) -> Value {
    let mut text = String::new();
    let full = format!("{ROOT}/{path}");
    if path.ends_with(".gz") {
        if let Ok(file) = std::fs::File::open(&full) {
            let _ = GzDecoder::new(file).read_to_string(&mut text);
        }
    } else {
        text = std::fs::read_to_string(&full).unwrap_or_default();
    }
    serde_json::from_str(&text).unwrap_or(Value::Null)
}

/// The contract of the shop tree (root, `domain`, `data`, `presentation`; the rules of H-typescript at the root)
/// after `change` edited its nodes.
pub(crate) fn contract(change: impl FnOnce(&mut Vec<(&'static str, Value)>)) -> Option<Contract> {
    tree(&shop_nodes(change))
        .ok()
        .map(|tree| tree.flat_contract())
}

/// The nodes of the shop tree after `change`.
pub(crate) fn shop_nodes(
    change: impl FnOnce(&mut Vec<(&'static str, Value)>),
) -> Vec<(&'static str, Value)> {
    let mut nodes = shop_with(ALL_RULES.iter().filter_map(|id| shop_rule(id)).collect());
    change(&mut nodes);
    nodes
}

/// The ids of the rules of the H-typescript contract, in its order.
pub(crate) const ALL_RULES: [&str; 9] = [
    "REQUIRES",
    "ASSIGNMENT",
    "LAYOUT",
    "COMPONENT-CYCLES",
    "MODULE-CYCLES",
    "DOMAIN-NO-DATA",
    "DATA-PEERS",
    "EXTERNAL-COMPLETE",
    "EXTERNAL-SHOP",
];

/// The H-typescript reply after `change`, as the store accepts it.
pub(crate) fn reply(change: impl FnOnce(&mut Value)) -> Option<archkeel_store::Ingested> {
    reply_or_refusal(change).ok()
}

/// The H-typescript reply after `change`, or the refusal of the store.
pub(crate) fn reply_or_refusal(
    change: impl FnOnce(&mut Value),
) -> Result<archkeel_store::Ingested, String> {
    let mut value = read_json("tests/golden/typescript/h-typescript.json.gz");
    value["facts"]["adapter"]["version"] = json!("0");
    value["facts"]["adapter"]["code_digest"] = json!("0".repeat(64));
    value["facts"]["runtime"] = json!({"name": "rust", "version": "1.88.0", "required": ">=1.88",
                                       "requirement_state": "declared"});
    value["facts"]["source"]["git_head"] = json!("a");
    value["facts"]["source"]["dirty"] = json!(false);
    value["facts"]["provider_bindings"] = json!([]);
    value["protocol_version"] = json!("15.0.0");
    // The golden form drops the validation table of the collector (AD-688); put it back.
    value["facts"]["validation"] = serde_json::from_str(include_str!(
        "../../../tests/golden/typescript/validation.json"
    ))
    .unwrap_or_default();
    value["provider_sources"] = json!([]);
    crate::external_tests::add_shop_transport(&mut value);
    change(&mut value);
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    let _ = encoder.write_all(value.to_string().as_bytes());
    let bytes = encoder.finish().unwrap_or_default();
    archkeel_store::ingest_reply(&bytes, 1 << 30)
}

/// The outcomes of the rules `ASSIGNMENT` and `LAYOUT`.
pub(crate) fn run(
    contract_change: impl FnOnce(&mut Vec<(&'static str, Value)>),
    reply_change: impl FnOnce(&mut Value),
) -> Vec<Outcome> {
    let (Some(contract), Some(reply)) = (contract(contract_change), reply(reply_change)) else {
        return Vec::new();
    };
    let Ok(model) = Model::derive(&contract, &reply, shop_settings()) else {
        return Vec::new();
    };
    evaluate(&model, None)
        .into_iter()
        .filter(|outcome| matches!(outcome.rule(), "ASSIGNMENT" | "LAYOUT"))
        .collect()
}

fn outcome<'a>(outcomes: &'a [Outcome], rule: &str) -> Option<&'a Outcome> {
    outcomes.iter().find(|outcome| outcome.rule() == rule)
}

pub(crate) fn decision(outcomes: &[Outcome], rule: &str) -> Option<Decision> {
    outcome(outcomes, rule).map(|outcome| outcome.decision().clone())
}

fn names(outcomes: &[Outcome], rule: &str) -> Vec<String> {
    outcome(outcomes, rule)
        .map(|outcome| outcome.violations().iter().map(name).collect())
        .unwrap_or_default()
}

fn name(violation: &Violation) -> String {
    match violation {
        Violation::FileSize(row) => row.path.clone(),
        Violation::Unassigned { name, .. } => name.clone(),
        Violation::NotAllowedChild { child, .. } => child.clone(),
        Violation::OutsideScope { cited, .. }
        | Violation::Undeclared { cited, .. }
        | Violation::Forbidden { cited, .. }
        | Violation::Peer { cited, .. }
        | Violation::Unrequired { cited, .. }
        | Violation::PrivateImport { cited, .. } => {
            format!("{} -> {}", cited.source_module, cited.target_module)
        }
        Violation::Publication(found) => found.name.clone(),
        Violation::OuterLayer(layered) => {
            format!(
                "{} -> {}",
                layered.source_component, layered.target_component
            )
        }
        Violation::Cycle(cyclic) => cyclic.members.join(" <> "),
        Violation::Construct(row) => row.owner.clone(),
        Violation::UnusedPublic(row) => format!("{}:{}", row.module, row.name),
    }
}

/// The node of a component of the shop: the flat id of H-typescript names the directory that owns it.
fn component(nodes: &mut [(&'static str, Value)], id: &str) -> Option<usize> {
    let directory = match id {
        "COMP-APP" => "",
        "COMP-DOMAIN" => "src/domain",
        "COMP-DATA" => "src/data",
        "COMP-PRESENTATION" => "src/presentation",
        _ => return None,
    };
    nodes.iter().position(|(path, _)| *path == directory)
}

/// A planned component `plan`: a directory with a node that claims nothing yet.
pub(crate) fn add_planned(nodes: &mut Vec<(&'static str, Value)>) {
    let mut planned = archkeel_contract::testing::node("plan");
    planned["lifecycle"] = json!("planned");
    nodes.push(("src/plan", planned));
}

/// The node of the component with this label (`app` is the root).
pub(crate) fn node_of<'a>(
    nodes: &'a mut [(&'static str, Value)],
    label: &str,
) -> Option<&'a mut Value> {
    let directory = match label {
        "app" => "",
        "domain" => "src/domain",
        "data" => "src/data",
        "presentation" => "src/presentation",
        _ => return None,
    };
    nodes
        .iter_mut()
        .find(|(path, _)| *path == directory)
        .map(|(_, node)| node)
}

/// Set a field of the node of a component. A flat claim by `packages` is the claim of `modules`; `planned` and
/// `exact_modules` add to the claim, and the root claims its own `main` first.
pub(crate) fn set_component(
    nodes: &mut [(&'static str, Value)],
    id: &str,
    key: &str,
    field: Value,
) {
    let Some(index) = component(nodes, id) else {
        return;
    };
    let node = &mut nodes[index].1;
    match key {
        "packages" => node["modules"] = field,
        "planned" | "exact_modules" => {
            let mut claim = node["modules"]
                .as_array()
                .cloned()
                .unwrap_or_else(|| vec![json!("shop.src.main_x2e_ts")]);
            claim.extend(field.as_array().cloned().unwrap_or_default());
            node["modules"] = Value::Array(claim);
        }
        _ => node[key] = field,
    }
}

pub(crate) fn set_rule(nodes: &mut [(&'static str, Value)], id: &str, key: &str, field: Value) {
    let rules = &mut nodes[0].1["rules"];
    let index = rules
        .as_array()
        .and_then(|rules| rules.iter().position(|rule| rule["id"] == id));
    if let Some(index) = index {
        rules[index][key] = field;
    }
}

fn unchanged<T>(_: &mut T) {}

/// The reason of a run whose rule `rule` selects no module of the reply (AD-378).
fn no_subjects(rule: &str) -> Reason {
    Reason::NotComplete(Cause::NoRuleSubjects(rule.to_owned()))
}

#[test]
fn a_clean_run_passes_with_the_scope_proof() {
    let outcomes = run(unchanged, unchanged);
    assert_eq!(outcomes.len(), 2);
    for outcome in &outcomes {
        let decision = outcome.decision();
        assert!(matches!(decision.verdict(), Verdict::Pass(_)));
        assert_eq!(decision.reason(), None);
        assert!(outcome.violations().is_empty());
    }
}

#[test]
fn a_module_without_an_owner_fails_with_the_ids_of_python() {
    let outcomes = run(
        |c| set_component(c, "COMP-DATA", "packages", json!(["shop.src.store"])),
        unchanged,
    );
    assert_eq!(decision(&outcomes, "ASSIGNMENT"), Some(Decision::fail()));
    let local = outcome(&outcomes, "ASSIGNMENT").and_then(|o| {
        o.violations()
            .iter()
            .find(|v| name(v) == "shop.src.data.local_x2e_ts")
    });
    let Some(Violation::Unassigned {
        id,
        fact_id,
        source,
        ..
    }) = local
    else {
        fail("one unassigned violation expected");
        return;
    };
    // `stable_id("VIO", "ASSIGNMENT", stable_id("MOD", "shop.src.data.local_x2e_ts"))`.
    assert_eq!(id, "VIO-671ede9c9771d825");
    assert_eq!(fact_id, "FILE-18a1182dc796d79c");
    assert_eq!(source, "shop");
    let mut found = names(&outcomes, "ASSIGNMENT");
    found.sort();
    assert_eq!(
        found,
        ["shop.src.data.local_x2e_ts", "shop.src.data.remote_x2e_ts"]
    );
}

#[test]
fn a_module_named_by_two_components_owns_nothing() {
    let outcomes = run(
        |c| {
            set_component(
                c,
                "COMP-APP",
                "exact_modules",
                json!(["shop.src.domain.order_x2e_ts"]),
            )
        },
        unchanged,
    );
    assert_eq!(
        names(&outcomes, "ASSIGNMENT"),
        ["shop.src.domain.order_x2e_ts"]
    );
}

#[test]
fn a_module_outside_the_rule_source_is_not_counted() {
    let outcomes = run(
        |c| {
            set_component(c, "COMP-DATA", "packages", json!(["shop.src.store"]));
            set_rule(c, "ASSIGNMENT", "source", json!("shop.src.domain"));
        },
        unchanged,
    );
    assert!(names(&outcomes, "ASSIGNMENT").is_empty());
    // The component with the empty package `shop.src.store` is irrelevant evidence for a rule over `shop.src.domain`:
    // it cannot change the verdict, so it does not block the PASS (`scope_order::needed`).
    assert!(
        decision(&outcomes, "ASSIGNMENT").is_some_and(|d| matches!(d.verdict(), Verdict::Pass(_)))
    );
}

#[test]
fn a_blank_module_without_an_owner_is_exempt() {
    let outcomes = run(
        |c| {
            set_component(
                c,
                "COMP-DATA",
                "packages",
                json!(["shop.src.data.remote_x2e_ts"]),
            )
        },
        |r| r["facts"]["files"][0]["blank"] = json!(true),
    );
    assert_eq!(outcomes.len(), 2, "the store accepts a blank file");
    assert!(names(&outcomes, "ASSIGNMENT").is_empty());
}

#[test]
fn a_source_without_modules_fails_the_subject_check_and_is_unknown() {
    let outcomes = run(
        |c| set_rule(c, "ASSIGNMENT", "source", json!("shop.absent")),
        unchanged,
    );
    let expected = Decision::unknown(no_subjects("ASSIGNMENT"));
    assert_eq!(decision(&outcomes, "ASSIGNMENT"), Some(expected));
}

#[test]
fn a_package_child_that_is_not_allowed_cites_the_first_module_of_the_package() {
    let outcomes = run(
        |c| {
            let allowed = json!([
                "shop.src.domain",
                "shop.src.presentation",
                "shop.src.main_x2e_ts"
            ]);
            set_rule(c, "LAYOUT", "allowed_children", allowed);
        },
        unchanged,
    );
    assert_eq!(decision(&outcomes, "LAYOUT"), Some(Decision::fail()));
    let Some(Violation::NotAllowedChild {
        id,
        fact_id,
        allowed,
        ..
    }) = outcome(&outcomes, "LAYOUT").and_then(|o| o.violations().first())
    else {
        fail("one layout violation expected");
        return;
    };
    assert_eq!(id, "VIO-bbf16d08d43f196c");
    assert_eq!(fact_id, "FILE-18a1182dc796d79c");
    assert_eq!(
        allowed,
        &[
            "shop.src.domain",
            "shop.src.main_x2e_ts",
            "shop.src.presentation"
        ]
    );
}

#[test]
fn a_module_child_and_a_child_of_a_shallow_root_are_violations() {
    let module_child = run(
        |c| {
            let allowed = json!(["shop.src.domain", "shop.src.data", "shop.src.presentation"]);
            set_rule(c, "LAYOUT", "allowed_children", allowed);
        },
        unchanged,
    );
    assert_eq!(names(&module_child, "LAYOUT"), ["shop.src.main_x2e_ts"]);
    let shallow = run(
        |c| {
            set_rule(c, "LAYOUT", "root", json!("shop"));
            set_rule(c, "LAYOUT", "allowed_children", json!([]));
        },
        unchanged,
    );
    assert_eq!(names(&shallow, "LAYOUT"), ["shop.src"]);
}

#[test]
fn a_root_without_modules_is_unknown() {
    let outcomes = run(
        |c| {
            set_rule(c, "LAYOUT", "root", json!("shop.absent"));
            set_rule(c, "LAYOUT", "allowed_children", json!([]));
        },
        unchanged,
    );
    let expected = Decision::unknown(no_subjects("LAYOUT"));
    assert_eq!(decision(&outcomes, "LAYOUT"), Some(expected));
}

/// A collection gap of the reply that no contract can drop.
fn with_gap(reply: &mut Value) {
    let gap = json!({
        "id": "UNKNOWN-0123456789abcdef",
        "evidence_class": "UNKNOWN",
        "area": "source",
        "kind": "collection_gap",
        "title": "unreadable",
        "subjects": ["shop.src.main_x2e_ts"],
        "evidence_ids": [],
        "fact_ids": [],
        "rule_ids": [],
        "provenance": [],
        "data": {"reason": "unreadable", "module": "shop.src.main_x2e_ts"}
    });
    // The coverage gap and its UNKNOWN record in the `unknowns` section (index 1).
    reply["facts"]["sections"][1]["records"] = json!([gap.clone()]);
    reply["facts"]["coverage"]["gaps"] = json!([gap]);
    reply["facts"]["coverage"]["full_scope"] = json!(false);
}

#[test]
fn a_gap_of_the_reply_gives_unknown_and_a_violation_still_fails() {
    let refusal = reply_or_refusal(with_gap).err();
    assert_eq!(refusal, None, "the store accepts a reply with a gap");
    let clean = run(unchanged, with_gap);
    let expected = Decision::unknown(Reason::Incomplete(Incomplete::CoverageGaps {
        whole: 1,
        reported: 1,
    }));
    assert_eq!(decision(&clean, "ASSIGNMENT"), Some(expected.clone()));
    assert_eq!(decision(&clean, "LAYOUT"), Some(expected));
    let failed = run(
        |c| set_component(c, "COMP-DATA", "packages", json!(["shop.src.store"])),
        with_gap,
    );
    assert_eq!(decision(&failed, "ASSIGNMENT"), Some(Decision::fail()));
}

#[test]
fn a_cycle_rule_without_the_scan_roots_names_them() {
    let (Some(contract), Some(reply)) = (contract(unchanged), reply(unchanged)) else {
        fail("the H-typescript contract and reply load");
        return;
    };
    let Ok(model) = Model::derive(&contract, &reply, crate::tests::unrooted_settings()) else {
        fail("the model derives");
        return;
    };
    let outcomes = evaluate(&model, None);
    let cycles = outcomes
        .iter()
        .find(|outcome| outcome.rule() == "MODULE-CYCLES");
    let reason = cycles.and_then(|outcome| outcome.decision().reason().cloned());
    // Slice S7 decides the kind; its receipt reads the roots, which these settings lack.
    assert_eq!(
        reason,
        Some(Reason::Unsupported(Unsupported::ScopeProof(
            archkeel_model::Part::ScanRoots
        )))
    );
}

#[test]
fn an_allowed_child_matches_by_its_whole_name_not_by_a_prefix() {
    let outcomes = run(
        |c| {
            let allowed = json!([
                "shop.src.dat",
                "shop.src.domain",
                "shop.src.presentation",
                "shop.src.main_x2e_ts"
            ]);
            set_rule(c, "LAYOUT", "allowed_children", allowed);
        },
        unchanged,
    );
    assert_eq!(names(&outcomes, "LAYOUT"), ["shop.src.data"]);
}

#[test]
fn the_receipt_comes_from_the_component_that_declares_the_source() {
    // `shop.src.none` has no module, but it is a package of `data`: the receipt holds the modules
    // of `data`, so the rule is not `NoSubjects` (it waits for the scope proof).
    let outcomes = run(
        |c| {
            set_component(
                c,
                "COMP-DATA",
                "packages",
                json!(["shop.src.data", "shop.src.none"]),
            );
            set_rule(c, "ASSIGNMENT", "source", json!("shop.src.none"));
        },
        unchanged,
    );
    assert_eq!(
        decision(&outcomes, "ASSIGNMENT"),
        Some(Decision::unknown(no_subjects("ASSIGNMENT")))
    );
}

#[test]
fn a_violation_cites_the_evidence_of_the_module_not_its_record_id() {
    let golden = read_json("tests/golden/typescript/h-typescript.json.gz");
    let expected = golden["facts"]["files"][0]["evidence_id"]
        .as_str()
        .map(str::to_owned);
    let outcomes = run(
        |c| set_component(c, "COMP-DATA", "packages", json!(["shop.src.store"])),
        unchanged,
    );
    let found = outcome(&outcomes, "ASSIGNMENT").and_then(|o| {
        o.violations().iter().find_map(|v| match v {
            Violation::Unassigned { name, evidence, .. }
                if name == "shop.src.data.local_x2e_ts" =>
            {
                Some(evidence.clone())
            }
            _ => None,
        })
    });
    assert!(expected.as_deref().is_some_and(|id| id.starts_with("EVD-")));
    assert_eq!(found, expected);
}

/// Fail the test with a message (clippy refuses `panic!` in this workspace).
fn fail(message: &str) {
    assert_eq!(message, "", "the test setup failed");
}

/// The settings that the shell sends for H-typescript: its namespace, its scan root, and no standard library.
/// The scan roots are part of the settings: without them no rule can state its coverage.
pub(crate) fn shop_settings() -> Settings {
    Settings::new("shop".to_owned(), shop_profile(), Vec::new())
        .with_producer(Producer::Trusted)
        .with_roots(vec!["src".to_owned()])
}

/// The settings of a run whose shell sent no scan roots: no rule can state its coverage.
pub(crate) fn unrooted_settings() -> Settings {
    Settings::new("shop".to_owned(), shop_profile(), Vec::new()).with_producer(Producer::Trusted)
}

/// The profile of the frozen reply, read from the reply (the sources name no language).
pub(crate) fn shop_profile() -> String {
    reply(|_| {}).map_or_else(String::new, |r| r.reply().facts.profile.as_str().to_owned())
}
