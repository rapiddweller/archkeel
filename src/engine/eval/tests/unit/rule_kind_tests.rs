// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The 13 rule kinds over marker-6 trees (S1). Each kind has a valid, a violating and an incomplete-evidence
//! case, and each test asserts the verdict of THAT rule alone: another rule of the same document fails (`NOISE`) and
//! must not change it.

use archkeel_model::Model;
use serde_json::{json, Value};

use crate::directory_tree_tests::authorized;

/// A rule that fails in every document: `data` imports `domain`. It sits beside the rule under test.
fn noise() -> Value {
    json!({"id": "NOISE", "kind": "forbidden_dependency", "source": "shop.src.data", "target": "shop.src.domain", "include_type_checking": true,
        "rationale": "Data must not use domain.", "provenance": ["docs/a.md"], "decided_by": "architect"})
}

pub(crate) fn rule(id: &str, kind: &str, fields: Value) -> Value {
    let mut rule = json!({"id": id, "kind": kind, "rationale": "Keep it.", "provenance": ["docs/a.md"], "decided_by": "architect"});
    for (key, value) in fields.as_object().into_iter().flatten() {
        rule[key] = value.clone();
    }
    rule
}

/// The authorized tree with exactly `rules` at the root and nothing beside them: the rule runs ALONE.
fn bare(rules: Vec<Value>) -> Vec<(&'static str, Value)> {
    let mut nodes = authorized();
    nodes[0].1["rules"] = json!(rules);
    nodes
}

/// The authorized tree with exactly `rules` at the root (plus `NOISE`).
fn tree(rules: Vec<Value>) -> Vec<(&'static str, Value)> {
    let mut nodes = authorized();
    let mut all = rules;
    all.push(noise());
    nodes[0].1["rules"] = json!(all);
    nodes
}

fn word(model: &Model, id: &str) -> String {
    let outcomes = crate::evaluate(model, None);
    assert!(
        crate::tree_tests::find(&outcomes, id).is_some(),
        "{id} has an outcome"
    );
    crate::tree_tests::verdict(&outcomes, id).0
}

/// One more import of the frozen reply, from the module `from` to the module `to` (names without the namespace).
pub(crate) fn with_import(value: &mut Value, from: &str, to: &str) {
    let name = |m: &str| format!("shop.src.{m}");
    let facts = &mut value["facts"];
    let records = facts["sections"]
        .as_array_mut()
        .and_then(|sections| sections.iter_mut().find(|s| s["name"] == "imports"))
        .and_then(|section| section["records"].as_array_mut())
        .expect("the imports section");
    let mut record = records
        .iter()
        .find(|r| r["data"]["source_module"] == json!(name(from)))
        .expect("a record of the source module")
        .clone();
    let id = format!("IMP_BINDING-{:016x}", records.len() * 7919);
    record["id"] = json!(id);
    record["data"]["source_module"] = json!(name(from));
    record["data"]["target_module"] = json!(name(to));
    record["data"]["source_package"] =
        json!(name(from).rsplit_once('.').map(|p| p.0).unwrap_or(""));
    record["data"]["target_package"] = json!(name(to).rsplit_once('.').map(|p| p.0).unwrap_or(""));
    record["subjects"] = json!([name(from), name(to)]);
    records.push(record);
    let file = |m: &str| format!("src/{}.ts", m.trim_end_matches("_x2e_ts").replace('.', "/"));
    facts["imports"]
        .as_array_mut()
        .expect("imports")
        .push(json!({
            "declaration_file": null, "file": file(to), "import_id": id, "kind": "local",
            "module": name(to), "runtime_file": file(to)
        }));
}

pub(crate) const LOCAL: &str = "data.local_x2e_ts";
pub(crate) const REMOTE: &str = "data.remote_x2e_ts";
pub(crate) const REPO: &str = "domain.repository_x2e_ts";

fn judge(nodes: &[(&'static str, Value)], root: &str, edge: Option<(&str, &str)>) -> String {
    let model = crate::directory_tree_tests::model_changed(nodes, root, |value| {
        if let Some((from, to)) = edge {
            with_import(value, from, to);
        }
    });
    word(&model, "R")
}

/// The three cases of one kind: the tree for a valid document, a violating one, and a scan that did not read
/// everything. `R` is the rule under test; `NOISE` fails in all three.
type NodeChange = fn(&mut [(&'static str, Value)]);

struct Kind {
    rules: Vec<Value>,
    violating_rules: Option<Vec<Value>>,
    violating_edge: Option<(&'static str, &'static str)>,
    violating_nodes: Option<NodeChange>,
}

fn run(kind: Kind) -> [String; 3] {
    let valid = judge(&tree(kind.rules.clone()), "src", None);
    let mut nodes = tree(kind.violating_rules.unwrap_or(kind.rules.clone()));
    if let Some(change) = kind.violating_nodes {
        change(&mut nodes);
    }
    let violating = judge(&nodes, "src", kind.violating_edge);
    // The rule runs alone here: no always-failing rule makes the run UNKNOWN for another reason.
    let incomplete = judge(&bare(kind.rules), "src/domain", None);
    [valid, violating, incomplete]
}

fn only(kind: &str, fields: Value) -> Vec<Value> {
    vec![rule("R", kind, fields)]
}

fn data_requires_nothing(nodes: &mut [(&'static str, Value)]) {
    nodes[2].1["requires"] = json!([]);
}

#[test]
fn complete_requires_has_its_three_verdicts() {
    let found = run(Kind {
        rules: only("complete_requires", json!({})),
        violating_rules: None,
        violating_edge: None,
        violating_nodes: Some(data_requires_nothing),
    });
    assert_eq!(found, ["PASS", "FAIL", "UNKNOWN"]);
}

#[test]
fn complete_assignment_has_its_three_verdicts() {
    let found = run(Kind {
        rules: only("complete_assignment", json!({"source": "shop"})),
        violating_rules: None,
        violating_edge: None,
        violating_nodes: Some(|nodes| nodes[0].1["owns"] = json!([])),
    });
    assert_eq!(found, ["PASS", "FAIL", "UNKNOWN"]);
    let model = crate::directory_tree_tests::model_scanning(&tree(Vec::new()), "src");
    assert_eq!(model.module_owners().len(), model.graph().module_count());
}

#[test]
fn files_in_separate_components_keep_their_ports_and_their_cycle() {
    use crate::directory_tree_tests::model_changed;
    use crate::tree_tests::{rows, verdict};
    use archkeel_contract::testing::{publishing, INDEX, ORDER, REPO as PORT};

    const INDEX_FILE: &str = "src/domain/index/index.ts";
    let move_index =
        |reply: &mut Value| move_fixture_file(reply, "src/domain/index.ts", INDEX_FILE);
    let mut nodes = authorized();
    nodes[0].1["rules"].as_array_mut().unwrap().push(rule(
        "CYCLE",
        "no_component_cycles",
        json!({}),
    ));
    nodes[1].1["owns"] = json!(["src/domain/repository.ts", "src/domain/order.ts"]);
    nodes[1].1["modules"] = json!([PORT, ORDER]);
    let mut index = publishing("index", &[INDEX]);
    index["owns"] = json!([INDEX_FILE]);
    nodes[3].1["requires"] = json!([
        {"component":"index", "modules":[INDEX], "through":[], "rationale":"Use the index."}
    ]);
    nodes.push(("src/domain/index", index));
    let denied = crate::evaluate(&model_changed(&nodes, "src", move_index), None);
    assert_eq!(verdict(&denied, "ASSIGN").0, "PASS");
    assert_eq!(verdict(&denied, "REQ").0, "FAIL");
    let mut crossings = rows(&denied, "REQ");
    crossings.sort();
    assert_eq!(crossings, ["index -> order", "index -> repository"]);
    nodes[4].1["requires"] = json!([
        {"component":"domain", "modules":[PORT, ORDER], "through":[], "rationale":"Publish the domain types."}
    ]);
    // The frozen type-only reexports have no symbol evidence.
    assert_eq!(
        word(&model_changed(&nodes, "src", move_index), "REQ"),
        "UNKNOWN"
    );
    let runtime = |value: &mut Value| {
        move_index(value);
        crate::direction_tests::point(2, PORT, "src/domain/repository.ts", false)(value);
        crate::direction_tests::point(3, ORDER, "src/domain/order.ts", false)(value);
        for record in crate::direction_tests::records(value) {
            if record["data"]["source_module"] == INDEX {
                record["data"]["symbols_known"] = json!(true);
            }
        }
    };
    let allowed = model_changed(&nodes, "src", runtime);
    assert_eq!(word(&allowed, "REQ"), "PASS");
    assert_eq!(word(&allowed, "CYCLE"), "PASS");
    nodes[4].1["requires"][0]["modules"] = json!([PORT]);
    let narrowed = crate::evaluate(&model_changed(&nodes, "src", runtime), None);
    assert_eq!(rows(&narrowed, "REQ"), ["index -> order"]);
    nodes[4].1["requires"][0]["modules"] = json!([PORT, ORDER]);
    let cycle = model_changed(&nodes, "src", |value| {
        runtime(value);
        crate::direction_tests::point(4, INDEX, INDEX_FILE, false)(value);
    });
    let outcomes = crate::evaluate(&cycle, None);
    assert_eq!(verdict(&outcomes, "CYCLE").0, "FAIL");
    assert_eq!(rows(&outcomes, "REQ"), ["repository -> index"]);
}

// Keep file records, coverage and evidence on the same path when a fixture file moves.
fn move_fixture_file(reply: &mut Value, from: &str, to: &str) {
    match reply {
        Value::Array(rows) => rows
            .iter_mut()
            .for_each(|row| move_fixture_file(row, from, to)),
        Value::Object(fields) => fields
            .values_mut()
            .for_each(|value| move_fixture_file(value, from, to)),
        Value::String(path) if path == from => *path = to.to_owned(),
        _ => {}
    }
}

#[test]
fn an_explicit_parent_cannot_take_files_below_a_restricted_child() {
    use archkeel_contract::testing::{node, LOCAL, REMOTE};

    let mut root = node("root");
    root["owns"] = json!(["src"]);
    root["rules"] = json!([rule(
        "ASSIGN",
        "complete_assignment",
        json!({"source": "shop"})
    )]);
    let mut data = node("data");
    data["owns"] = json!([]);
    let nodes = [("", root), ("src/data", data)];
    let model = crate::directory_tree_tests::model_scanning(&nodes, "src");
    let outcomes = crate::evaluate(&model, None);
    assert_eq!(crate::tree_tests::verdict(&outcomes, "ASSIGN").0, "FAIL");
    let mut unowned = crate::tree_tests::rows(&outcomes, "ASSIGN");
    unowned.sort();
    assert_eq!(unowned, [LOCAL, REMOTE]);
}

#[test]
fn a_published_but_unclaimed_sibling_is_not_taken_by_the_parent() {
    let mut nodes = authorized();
    nodes[0].1["rules"].as_array_mut().unwrap().push(rule(
        "CYCLE",
        "no_component_cycles",
        json!({}),
    ));
    nodes[2].1["owns"] = json!(["src/data/remote.ts"]);
    let model = crate::directory_tree_tests::model_scanning(&nodes, "src");
    let outcomes = crate::evaluate(&model, None);
    assert_eq!(
        crate::tree_tests::rows(&outcomes, "ASSIGN"),
        [archkeel_contract::testing::LOCAL]
    );
    assert_eq!(crate::tree_tests::verdict(&outcomes, "REQ").0, "UNKNOWN");
    assert_eq!(crate::tree_tests::verdict(&outcomes, "CYCLE").0, "UNKNOWN");
}

#[test]
fn a_disjoint_claim_needs_evidence_for_each_path() {
    use crate::directory_tree_tests::model_scanning;
    let mut nodes = authorized();
    nodes[0].1["owns"] = json!([]);
    nodes[2].0 = "src";
    nodes[2].1["owns"] = json!(["src/data", "src/main.ts"]);
    nodes[2].1["requires"] = json!([nodes[2].1["requires"][0], nodes[0].1["requires"][1]]);
    let model = model_scanning(&nodes, "src");
    assert_eq!(word(&model, "ASSIGN"), "PASS");
    assert_eq!(word(&model, "REQ"), "PASS");
    let owners = model.module_owners();
    assert_eq!(
        owners["shop.src.main_x2e_ts"],
        owners[archkeel_contract::testing::LOCAL]
    );
    for missing in ["src/absent.ts", "src/elsewhere"] {
        nodes[2].1["owns"] = json!(["src/data", "src/main.ts", missing]);
        let model = model_scanning(&nodes, "src");
        assert_eq!(word(&model, "REQ"), "UNKNOWN");
        assert_eq!(word(&model, "ASSIGN"), "UNKNOWN");
    }
}

#[test]
fn root_layout_has_its_three_verdicts() {
    let layout = |children: &[&str]| {
        only(
            "root_layout",
            json!({"root": "shop.src", "allowed_children": children}),
        )
    };
    let all = [
        "shop.src.domain",
        "shop.src.data",
        "shop.src.presentation",
        "shop.src.main_x2e_ts",
    ];
    let found = run(Kind {
        rules: layout(&all),
        violating_rules: Some(layout(&all[..3])),
        violating_edge: None,
        violating_nodes: None,
    });
    assert_eq!(found, ["PASS", "FAIL", "UNKNOWN"]);
}

fn external_rules() -> Vec<Value> {
    vec![
        rule("R", "complete_external_scope", json!({"source": "shop"})),
        rule(
            "SCOPE",
            "external_dependency_scope",
            json!({"dependency": "@shop/transport", "allowed_sources": ["shop.src.data"]}),
        ),
    ]
}

#[test]
fn complete_external_scope_has_its_three_verdicts() {
    let found = run(Kind {
        rules: external_rules(),
        violating_rules: Some(only("complete_external_scope", json!({"source": "shop"}))),
        violating_edge: None,
        violating_nodes: None,
    });
    assert_eq!(found, ["PASS", "FAIL", "UNKNOWN"]);
}

#[test]
fn external_dependency_scope_has_its_three_verdicts() {
    let scope = |from: &str| {
        only(
            "external_dependency_scope",
            json!({"dependency": "@shop/transport", "allowed_sources": [from]}),
        )
    };
    let found = run(Kind {
        rules: scope("shop.src.data"),
        violating_rules: Some(scope("shop.src.domain")),
        violating_edge: None,
        violating_nodes: None,
    });
    assert_eq!(found, ["PASS", "FAIL", "UNKNOWN"]);
}

#[test]
fn no_component_cycles_has_its_three_verdicts() {
    let found = run(Kind {
        rules: only("no_component_cycles", json!({})),
        violating_rules: None,
        violating_edge: Some((REPO, LOCAL)),
        violating_nodes: None,
    });
    assert_eq!(found, ["PASS", "FAIL", "UNKNOWN"]);
}

#[test]
fn sibling_isolation_has_its_three_verdicts() {
    let found = run(Kind {
        rules: only(
            "sibling_isolation",
            json!({"members": ["shop.src.data.local_x2e_ts", "shop.src.data.remote_x2e_ts"]}),
        ),
        violating_rules: None,
        violating_edge: Some((LOCAL, REMOTE)),
        violating_nodes: None,
    });
    assert_eq!(found, ["PASS", "FAIL", "UNKNOWN"]);
}

#[test]
fn forbidden_dependency_has_its_three_verdicts() {
    let forbid = |source: &str, target: &str| {
        only(
            "forbidden_dependency",
            json!({"source": source, "target": target, "include_type_checking": true}),
        )
    };
    let found = run(Kind {
        rules: forbid("shop.src.domain", "shop.src.data"),
        violating_rules: Some(forbid("shop.src.data", "shop.src.domain")),
        violating_edge: None,
        violating_nodes: None,
    });
    assert_eq!(found, ["PASS", "FAIL", "UNKNOWN"]);
}

pub(crate) fn with_layers(nodes: &mut [(&'static str, Value)]) {
    nodes[1].1["layer"] = json!("Core");
    nodes[2].1["layer"] = json!("Adapters");
    nodes[3].1["layer"] = json!("Edge");
    nodes[0].1["layer"] = json!("Edge");
}

#[test]
fn layer_order_has_its_three_verdicts() {
    let order = |layers: [&str; 3]| only("layer_order", json!({"layers": layers}));
    let valid = tree(order(["Core", "Adapters", "Edge"]));
    let mut valid = valid;
    with_layers(&mut valid);
    let mut violating = tree(order(["Edge", "Adapters", "Core"]));
    with_layers(&mut violating);
    assert_eq!(judge(&valid, "src", None), "PASS");
    assert_eq!(judge(&violating, "src", None), "FAIL");
    let mut alone = bare(order(["Core", "Adapters", "Edge"]));
    with_layers(&mut alone);
    assert_eq!(judge(&alone, "src/domain", None), "UNKNOWN");
}

pub(crate) fn sized(
    lines: u64,
    listing_error: Option<&str>,
) -> impl FnOnce(archkeel_model::Settings) -> archkeel_model::Settings + '_ {
    use archkeel_facts::data::file_sizes::FileSizes;
    move |settings| {
        settings.with_file_sizes(std::collections::BTreeMap::from([(
            "R".to_owned(),
            FileSizes {
                lines: std::collections::BTreeMap::from([("src/main.ts".to_owned(), lines)]),
                listing_error: listing_error.map(str::to_owned),
                unreadable: Vec::new(),
            },
        )]))
    }
}

#[test]
fn limit_has_its_three_verdicts() {
    let rules = only(
        "limit",
        json!({"source": {"include": ["src/**"]}, "metric": "physical_lines", "unit": "file", "max": 500}),
    );
    let judged = |lines: u64, error: Option<&str>| {
        let model = crate::directory_tree_tests::model_set(
            &tree(rules.clone()),
            "src",
            |_| {},
            sized(lines, error),
        );
        word(&model, "R")
    };
    assert_eq!(judged(10, None), "PASS");
    assert_eq!(judged(600, None), "FAIL");
    assert_eq!(
        judged(10, Some("Git could not list every source file")),
        "UNKNOWN"
    );
}

/// One construct site in the module `data.local`: what a collector reports for a written `==` on a string.
fn with_construct(value: &mut Value) {
    let owner = "shop.src.data.local_x2e_ts";
    let evidence = value["facts"]["files"][0]["evidence_id"].clone();
    let record = json!({"id": "CONSTRUCT-site", "evidence_class": "FACT", "area": "constructs",
        "kind": "string_literal_compare", "title": "original", "subjects": [owner],
        "evidence_ids": [evidence], "fact_ids": [], "rule_ids": [], "provenance": [],
        "data": {"owner": owner, "construct": "string_literal_compare"}});
    for section in value["facts"]["sections"]
        .as_array_mut()
        .into_iter()
        .flatten()
    {
        if section["name"] == "constructs" {
            section["records"] = json!([record]);
        }
    }
}

/// `forbidden_construct` over the TypeScript reply: a written site fails; the absence of a site is UNKNOWN, because
/// this adapter's support is partial and a partial adapter cannot prove absence; a narrower scan is UNKNOWN too.
/// A PASS needs an adapter with a full receipt (Python or Rust): not covered here (named gap of this PR).
#[test]
fn forbidden_construct_has_its_verdicts_over_the_typescript_reply() {
    let rules = only(
        "forbidden_construct",
        json!({"source": "shop", "constructs": ["string_literal_compare"]}),
    );
    let judged = |root: &str, site: bool| {
        let model =
            crate::directory_tree_tests::model_changed(&tree(rules.clone()), root, |value| {
                if site {
                    with_construct(value);
                }
            });
        word(&model, "R")
    };
    assert_eq!(judged("src", true), "FAIL");
    assert_eq!(judged("src", false), "UNKNOWN");
    let alone = crate::directory_tree_tests::model_changed(&bare(rules), "src/domain", |_| {});
    assert_eq!(word(&alone, "R"), "UNKNOWN");
}
