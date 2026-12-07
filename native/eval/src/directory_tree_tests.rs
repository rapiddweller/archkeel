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

fn node(id: &str) -> Value {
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

fn root() -> Value {
    let mut root = node("shop");
    root["rules"] = json!([{"id": "REQ", "kind": "complete_requires", "rationale": "Use only where granted.",
        "provenance": ["docs/a.md"], "decided_by": "architect"},
        {"id": "ASSIGN", "kind": "complete_assignment", "source": "shop", "rationale": "Every module has an owner.",
        "provenance": ["docs/a.md"], "decided_by": "architect"}]);
    root
}

const REPO: &str = "shop.src.domain.repository_x2e_ts";
const INDEX: &str = "shop.src.domain.index_x2e_ts";
const LOCAL: &str = "shop.src.data.local_x2e_ts";
const PAGE: &str = "shop.src.presentation.page_x2e_ts";

/// A component that publishes whole modules (the TypeScript form: the frozen reply is TypeScript).
fn publishing(id: &str, modules: &[&str]) -> Value {
    let mut item = node(id);
    item["modules"] = json!(modules);
    item
}

fn module_grant(component: &str, modules: &[&str]) -> Value {
    json!({"component": component, "rationale": "Use it.", "through": [], "modules": modules})
}

/// Every crossing of the reply has a grant to a published module.
fn authorized() -> Vec<(&'static str, Value)> {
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
fn by_operation() -> Vec<(&'static str, Value)> {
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
    let tree = assemble_directory_tree(&repo(nodes)).expect("the tree assembles");
    let graph = Graph::derive(
        &reply(|_| {}).expect("reply"),
        shop_settings().with_roots(vec!["src".to_owned()]),
    )
    .expect("graph");
    Model::of_directories(&tree.flat_contract(), graph, None)
        .map_err(|e| e.1.to_string())
        .expect("model")
}

/// The word, the cited sites and the exact reason of the rule `REQ`; the rule must have an outcome.
fn requires_verdict(nodes: &[(&str, Value)]) -> (String, Vec<String>, String) {
    let outcomes = crate::evaluate(&model_of(nodes), None);
    assert!(
        crate::tree_tests::find(&outcomes, "REQ").is_some(),
        "the rule REQ has an outcome"
    );
    let (word, reason) = crate::tree_tests::verdict(&outcomes, "REQ");
    let why = reason.map(|reason| reason.to_string()).unwrap_or_default();
    (word, crate::tree_tests::rows(&outcomes, "REQ"), why)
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
