// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! S5a, S6a and S9a: a hand-written marker-6 directory tree over the frozen H-typescript reply. The
//! directories give the owners; the grants give the permission; `complete_requires` judges each crossing.

use archkeel_contract::policy::assemble_directory_tree;
use archkeel_model::Model;
use serde_json::{json, Value};

use crate::tests::{reply, shop_settings};

pub(crate) use archkeel_contract::testing::{authorized, by_operation, repo, LOCAL, PAGE, REPO};

fn model_of(nodes: &[(&str, Value)]) -> Model {
    model_scanning(nodes, "src")
}

/// The frozen reply of a scan that read only the files below `root`: the records of the other files are gone.
/// `root` is one scan root, or several separated by a comma: the reply keeps the files below each of them.
pub(crate) fn narrowed(value: &mut Value, root: &str) {
    let roots: Vec<&str> = root.split(',').collect();
    let below = |file: &str| {
        roots
            .iter()
            .any(|root| file.starts_with(&format!("{root}/")))
    };
    let keep = |item: &Value, key: &str| item[key].as_str().is_some_and(below);
    let facts = &mut value["facts"];
    facts["source"]["scope"] = json!(roots
        .iter()
        .map(|root| format!("{root}/**"))
        .collect::<Vec<_>>());
    let kept: Vec<Value> = facts["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| keep(f, "rel_path"))
        .cloned()
        .collect();
    facts["files"] = json!(kept);
    facts["coverage"]["selected_files"] = json!(facts["coverage"]["selected_files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f.as_str().is_some_and(below))
        .cloned()
        .collect::<Vec<_>>());
    facts["coverage"]["files_parsed"] = json!(kept.len());
    facts["coverage"]["files_read"] = json!(kept.len());
    facts["evidence"] = json!(facts["evidence"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| keep(e, "file"))
        .cloned()
        .collect::<Vec<_>>());
    facts["inputs"] = json!(facts["inputs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["role"] != "selected" || keep(i, "path"))
        .cloned()
        .collect::<Vec<_>>());
    let evidence: Vec<String> = facts["evidence"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e["id"].as_str().map(str::to_owned))
        .collect();
    for section in facts["sections"].as_array_mut().into_iter().flatten() {
        let records: Vec<Value> = section["records"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| {
                r["evidence_ids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .all(|id| {
                        id.as_str()
                            .is_some_and(|id| evidence.iter().any(|e| e == id))
                    })
            })
            .cloned()
            .collect();
        section["records"] = json!(records);
    }
    // A record names the facts that it rests on: keep only the facts that remain.
    let known: Vec<String> = facts["sections"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|section| section["records"].as_array().cloned().unwrap_or_default())
        .filter_map(|record| record["id"].as_str().map(str::to_owned))
        .collect();
    for section in facts["sections"].as_array_mut().into_iter().flatten() {
        for record in section["records"].as_array_mut().into_iter().flatten() {
            let kept: Vec<Value> = record["fact_ids"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|id| id.as_str().is_some_and(|id| known.iter().any(|k| k == id)))
                .cloned()
                .collect();
            record["fact_ids"] = json!(kept);
        }
    }
    let kept_imports: Vec<String> = facts["sections"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["name"] == "imports")
        .flat_map(|s| s["records"].as_array().cloned().unwrap_or_default())
        .filter_map(|r| r["id"].as_str().map(str::to_owned))
        .collect();
    facts["imports"] = json!(facts["imports"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["import_id"]
            .as_str()
            .is_some_and(|id| kept_imports.iter().any(|k| k == id)))
        .cloned()
        .collect::<Vec<_>>());
}

/// The same tree, with a scan whose root is narrower than the directories of the tree.
pub(crate) fn model_scanning(nodes: &[(&str, Value)], root: &str) -> Model {
    model_changed(nodes, root, |_| {})
}

/// The same, over a reply that `change` has changed first (for example one more import).
pub(crate) fn model_changed(
    nodes: &[(&str, Value)],
    root: &str,
    change: impl FnOnce(&mut Value),
) -> Model {
    model_set(nodes, root, change, |settings| settings)
}

/// The same, with the settings of the run changed too (for example the measured file sizes).
pub(crate) fn model_set(
    nodes: &[(&str, Value)],
    root: &str,
    change: impl FnOnce(&mut Value),
    settings: impl FnOnce(archkeel_model::Settings) -> archkeel_model::Settings,
) -> Model {
    let tree = assemble_directory_tree(&repo(nodes)).expect("the tree assembles");
    let graph = crate::tests::derive_graph(
        &crate::tests::reply_or_refusal(|value| {
            if root != "src" {
                narrowed(value, root)
            }
            change(value);
        })
        .expect("reply"),
        settings(
            shop_settings()
                .with_roots(root.split(',').map(str::to_owned).collect())
                .with_contract_source(".archkeel.json", nodes[0].1.to_string().as_bytes()),
        ),
    )
    .expect("graph");
    Model::of_directories(&tree.comparison().clone(), graph, None)
        .map_err(|e| e.1.to_string())
        .expect("model")
}

/// The word, the cited sites and the exact reason of the rule `REQ`; the rule must have an outcome.
fn requires_verdict(nodes: &[(&str, Value)]) -> (String, Vec<String>, String) {
    verdict_of(&model_of(nodes))
}

fn verdict_of(model: &Model) -> (String, Vec<String>, String) {
    let outcomes = crate::evaluate(model, None);
    assert!(
        crate::tree_tests::find(&outcomes, "REQ").is_some(),
        "the rule REQ has an outcome"
    );
    let (word, reason) = crate::tree_tests::verdict(&outcomes, "REQ");
    let why = reason.map(|reason| reason.to_string()).unwrap_or_default();
    (word, crate::tree_tests::rows(&outcomes, "REQ"), why)
}

/// Codex #2495 P1. Components whose directories lie outside the scan root claim no module, so a receipt
/// that reads the claims finds nothing to check: the rule must not pass for files that were never scanned.
#[test]
fn a_component_directory_outside_the_scan_root_is_unknown_and_never_pass() {
    let (word, rows, why) = verdict_of(&model_scanning(&authorized(), "src/domain"));
    assert_ne!(
        word, "PASS",
        "data and presentation were not scanned: {rows:?} {why}"
    );
    assert_eq!(word, "UNKNOWN", "{rows:?} {why}");
}

#[test]
fn s5a_the_directories_give_the_owners_and_the_deepest_directory_wins() {
    let model = model_of(&authorized());
    let owner = |module: &str| {
        model
            .module_owners()
            .get(module)
            .and_then(|id| model.component_by_id(*id))
            .map(|component| component.label().as_text().to_owned())
    };
    assert_eq!(owner(REPO).as_deref(), Some("domain"));
    assert_eq!(owner(LOCAL).as_deref(), Some("data"));
    assert_eq!(owner(PAGE).as_deref(), Some("presentation"));
    assert_eq!(
        owner("shop.src.main_x2e_ts").as_deref(),
        Some("shop"),
        "the root owns what no child directory holds"
    );
}

#[test]
fn s9a_authorized_access_passes() {
    assert_eq!(
        requires_verdict(&authorized()),
        ("PASS".to_owned(), Vec::new(), String::new())
    );
}

#[test]
fn s9a_unauthorized_access_fails_at_the_violation_site() {
    let mut nodes = authorized();
    nodes[2].1["requires"] = json!([]);
    let (word, rows, why) = requires_verdict(&nodes);
    assert_eq!(word, "FAIL");
    assert_eq!(rows, ["local -> repository", "remote -> repository"]);
    assert_eq!(why, "");
}

#[test]
fn s9a_missing_evidence_is_unknown_and_never_pass() {
    let (word, rows, why) = requires_verdict(&by_operation());
    assert_eq!(word, "UNKNOWN");
    assert!(rows.is_empty(), "{rows:?}");
    assert_eq!(why, "incomplete scope: the rule left 3 imports undecided");
}

#[test]
fn s5a_directory_nodes_carry_no_explicit_modules_until_model_derives_directory_ownership() {
    // Directory nodes declare no explicit modules in the contract; `Model::of_directories` derives ownership.
    let tree = assemble_directory_tree(&repo(&authorized())).expect("the tree assembles");
    assert!(tree
        .comparison()
        .components()
        .iter()
        .all(|component| component.exact_modules().is_empty()));
    let graph = crate::tests::derive_graph(
        &reply(|_| {}).expect("reply"),
        shop_settings().with_roots(vec!["src".to_owned()]),
    )
    .expect("graph");
    let model = Model::of_directories(&tree.comparison().clone(), graph, None)
        .map_err(|e| e.1.to_string())
        .expect("model");
    assert!(!model.module_owners().is_empty());
}

#[test]
fn s6a_an_empty_through_permits_nothing() {
    let mut nodes = authorized();
    nodes[2].1["requires"] =
        json!([{"component": "domain", "rationale": "Name its types.", "through": []}]);
    let (word, rows, why) = requires_verdict(&nodes);
    assert_eq!(word, "FAIL");
    assert_eq!(rows, ["local -> repository", "remote -> repository"]);
    assert_eq!(why, "");
}

fn owner_findings(
    contract: &archkeel_contract::Contract,
    model: &archkeel_model::ModelTree,
    owners: crate::Owners,
) -> usize {
    let namespaces = ["shop".to_owned()];
    let rows = crate::contract_hygiene(
        contract,
        crate::HygieneScope {
            namespaces: &namespaces,
            sdk: &[],
        },
        Some(model),
        owners,
    );
    rows.findings
        .iter()
        .filter(|(finding, _)| finding.0 == archkeel_facts::reason::GapKind::ReferencePublicOwner)
        .count()
}

#[test]
fn the_owner_source_is_typed_a_directory_contract_reads_the_model() {
    // v6: the components list no package; the model owns by directory.
    let tree = assemble_directory_tree(&repo(&authorized())).expect("the tree assembles");
    let contract = tree.comparison().clone();
    let graph = crate::tests::derive_graph(
        &reply(|_| {}).expect("reply"),
        shop_settings().with_roots(vec!["src".to_owned()]),
    )
    .expect("graph");
    let models = archkeel_model::ModelTree::of_directories(&contract, graph, None)
        .map_err(|e| e.1.to_string())
        .expect("models");
    assert_eq!(owner_findings(&contract, &models, crate::Owners::Model), 0);
    assert!(
        owner_findings(&contract, &models, crate::Owners::Declared) > 0,
        "without the model the same entries read as foreign: the discriminator is the only difference"
    );
}
