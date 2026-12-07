// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! S5a, S6a and S9a: a hand-written marker-6 directory tree over the frozen H-typescript reply. The
//! directories give the owners; the grants give the permission; `complete_requires` judges each crossing.

use std::collections::BTreeMap;

use archkeel_contract::policy::{assemble_directory_tree, ReadFailure, TreeReader};
use archkeel_model::{Graph, Model};
use serde_json::{json, Value};

use crate::tests::{reply, shop_settings};

#[derive(Default)]
struct Repo(BTreeMap<String, Vec<u8>>);

impl TreeReader for Repo {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
        Ok(self.0.get(path).cloned())
    }

    fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        let below = self
            .0
            .keys()
            .filter_map(|file| file.strip_suffix("/.archkeel.json"));
        let children: std::collections::BTreeSet<String> = below
            .filter_map(|path| path.strip_prefix(&prefix))
            .filter_map(|rest| rest.split('/').next())
            .map(|name| format!("{prefix}{name}"))
            .collect();
        Ok(children.into_iter().collect())
    }
}

pub(crate) fn node(id: &str) -> Value {
    json!({"schema": "archkeel-contract-6", "id": id, "responsibilities": ["Own its directory."]})
}

fn repo(nodes: &[(&str, Value)]) -> Repo {
    let mut repo = Repo::default();
    for (dir, value) in nodes {
        let file = if dir.is_empty() {
            ".archkeel.json".to_owned()
        } else {
            format!("{dir}/.archkeel.json")
        };
        repo.0.insert(file, value.to_string().into_bytes());
    }
    repo
}

pub(crate) fn root() -> Value {
    let mut root = node("shop");
    root["rules"] = json!([{"id": "REQ", "kind": "complete_requires", "rationale": "Use only where granted.",
        "provenance": ["docs/a.md"], "decided_by": "architect"},
        {"id": "ASSIGN", "kind": "complete_assignment", "source": "shop", "rationale": "Every module has an owner.",
        "provenance": ["docs/a.md"], "decided_by": "architect"}]);
    root
}

pub(crate) const REPO: &str = "shop.src.domain.repository_x2e_ts";
pub(crate) const INDEX: &str = "shop.src.domain.index_x2e_ts";
pub(crate) const LOCAL: &str = "shop.src.data.local_x2e_ts";
pub(crate) const PAGE: &str = "shop.src.presentation.page_x2e_ts";

/// A component that publishes whole modules (the TypeScript form: the frozen reply is TypeScript).
pub(crate) fn publishing(id: &str, modules: &[&str]) -> Value {
    let mut item = node(id);
    item["modules"] = json!(modules);
    item
}

pub(crate) fn module_grant(component: &str, modules: &[&str]) -> Value {
    json!({"component": component, "rationale": "Use it.", "through": [], "modules": modules})
}

/// Every crossing of the reply has a grant to a published module.
pub(crate) fn authorized() -> Vec<(&'static str, Value)> {
    let mut data = publishing("data", &[LOCAL]);
    data["requires"] = json!([module_grant("domain", &[REPO])]);
    let mut presentation = publishing("presentation", &[PAGE]);
    presentation["requires"] = json!([module_grant("domain", &[INDEX, REPO])]);
    let mut root = root();
    root["requires"] = json!([
        module_grant("data", &[LOCAL]),
        module_grant("presentation", &[PAGE])
    ]);
    vec![
        ("", root),
        ("src/domain", publishing("domain", &[REPO, INDEX])),
        ("src/data", data),
        ("src/presentation", presentation),
    ]
}

/// The same crossings granted through operations with bindings: the frozen reply carries no symbol
/// evidence for the modules, so the publication of an item is not decided.
pub(crate) fn by_operation() -> Vec<(&'static str, Value)> {
    let op = |id: &str, name: &str, binding: &str| {
        let mut item = node(id);
        item["provides"] =
            json!([{"id": "ports", "operations": [{"name": name, "binding": binding}]}]);
        item
    };
    let grant = |component: &str, operation: &str| json!({"component": component, "rationale": "Use it.", "through": [format!("ports.{operation}")]});
    let mut data = op("data", "run_local", &format!("{LOCAL}:local"));
    data["requires"] = json!([grant("domain", "use_repo")]);
    let mut presentation = op("presentation", "show", &format!("{PAGE}:page"));
    presentation["requires"] = json!([grant("domain", "use_index")]);
    let mut root = root();
    root["requires"] = json!([grant("data", "run_local"), grant("presentation", "show")]);
    let mut domain = op("domain", "use_repo", &format!("{REPO}:OrderRepository"));
    domain["provides"][0]["operations"]
        .as_array_mut()
        .expect("operations")
        .push(json!({"name": "use_index", "binding": format!("{INDEX}:OrderRepository")}));
    vec![
        ("", root),
        ("src/domain", domain),
        ("src/data", data),
        ("src/presentation", presentation),
    ]
}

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
    let graph = Graph::derive(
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
    Model::of_directories(&tree.flat_contract(), graph, None)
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
fn s5a_a_flat_contract_owns_by_its_packages_as_before() {
    // A flat component has no directory: the directory rule never touches it (parity of the unchanged path).
    let flat = include_str!("../../../fixtures/H-typescript/architecture-contract.json");
    let parsed = archkeel_contract::parse(flat.as_bytes()).expect("flat contract");
    assert!(matches!(
        parsed,
        archkeel_contract::ParsedContract::Complete(_)
    ));
    let archkeel_contract::ParsedContract::Complete(contract) = parsed else {
        return;
    };
    let graph = Graph::derive(&reply(|_| {}).expect("reply"), shop_settings()).expect("graph");
    let model = Model::of(&contract, graph, None)
        .map_err(|e| e.1.to_string())
        .expect("model");
    assert_eq!(model.module_owners().len(), 7);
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
fn s5a_mutation_without_the_directory_rule_nothing_is_owned() {
    // The same tree through the ordinary constructor: no component has a package, so no module has an owner.
    let tree = assemble_directory_tree(&repo(&authorized())).expect("the tree assembles");
    let graph = Graph::derive(
        &reply(|_| {}).expect("reply"),
        shop_settings().with_roots(vec!["src".to_owned()]),
    )
    .expect("graph");
    let model = Model::of(&tree.flat_contract(), graph, None)
        .map_err(|e| e.1.to_string())
        .expect("model");
    assert!(model.module_owners().is_empty());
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
    let rows = crate::contract_hygiene(
        contract,
        ("shop", &[]),
        Some(model),
        owners,
        (&[], None),
        None,
        false,
    );
    rows.findings
        .iter()
        .filter(|(finding, _)| finding.0 == archkeel_facts::reason::GapKind::ReferencePublicOwner)
        .count()
}

#[test]
fn the_owner_source_is_typed_a_directory_contract_reads_the_model_and_a_flat_one_its_declarations()
{
    // v6: the components list no package; the model owns by directory.
    let tree = assemble_directory_tree(&repo(&authorized())).expect("the tree assembles");
    let contract = tree.flat_contract();
    let graph = Graph::derive(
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

    // A flat contract: its declared packages decide, whatever model it is paired with. The entry of `data`
    // names a module of `domain`; the row count of the model equals the component count.
    let text = include_str!("../../../fixtures/H-typescript/architecture-contract.json");
    let mut value: Value = serde_json::from_str(text).expect("the contract is JSON");
    for component in value["components"].as_array_mut().expect("components") {
        if component["label"] == "data" {
            component["public"] = json!([REPO]);
        }
    }
    let parsed = archkeel_contract::parse(value.to_string().as_bytes()).expect("flat contract");
    let archkeel_contract::ParsedContract::Complete(flat) = parsed else {
        return;
    };
    let graph = Graph::derive(&reply(|_| {}).expect("reply"), shop_settings()).expect("graph");
    let paired = archkeel_model::ModelTree::of_directories(&contract, graph, None)
        .map_err(|e| e.1.to_string())
        .expect("a model of another contract with the same component count");
    assert_eq!(
        paired.root().component_rows().count(),
        flat.components().len()
    );
    assert_eq!(owner_findings(&flat, &paired, crate::Owners::Declared), 1);
}

/// Review of #2507: the receipts treat a component with no directory as one that has a claim. That holds because
/// the flat parser refuses an unplanned component with no claim, and a marker-6 component always has a
/// directory.
#[test]
fn a_pathless_component_always_has_a_claim_and_a_marker_6_component_always_has_a_directory() {
    let mut contract: Value = serde_json::from_str(include_str!(
        "../../../fixtures/H-typescript/architecture-contract.json"
    ))
    .expect("the flat fixture");
    contract["components"].as_array_mut().expect("components").push(json!({
        "id": "COMP-GHOST", "label": "ghost", "packages": [], "public": [], "forbidden_responsibilities": [],
        "responsibilities": ["Hold nothing yet."], "provenance": ["docs/architecture/shop.md"], "requires": []
    }));
    let refused = archkeel_contract::parse(contract.to_string().as_bytes());
    assert!(
        matches!(&refused, Err(error) if error.message.contains("must claim at least one package or exact module")),
        "{refused:?}"
    );
    let model = model_of(&authorized());
    assert!(model
        .components()
        .iter()
        .all(|(_, component)| component.path().is_some()));
}
