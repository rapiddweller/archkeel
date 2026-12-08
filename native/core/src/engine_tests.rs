// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::io::{Read, Write};

use flate2::read::GzDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde_json::{json, Value};

use std::collections::BTreeMap;

use archkeel_contract::testing::{shop_rule, shop_with};
use archkeel_model::{Input, Reason, Settings, Unsupported};
use archkeel_report::Section;
use archkeel_report::{Named, RuleReasons};

use super::{Answer, Engine};
use crate::contract::ContractState;
use crate::ingest::ReplyState;
use crate::request::Request;

const LIMIT: u64 = 1 << 30;

/// The frame of the ruling of the engine, and the reason of each rule without a decision (`*`
/// for one reason of the whole contract).
pub(crate) fn ruled(engine: &mut Engine, named: Named) -> (Value, BTreeMap<String, String>) {
    let ruling = engine
        .rule(named, Default::default(), false, &[])
        .expect("a consistent ruling")
        .ruling;
    let reasons = match ruling.unsupported() {
        RuleReasons::Each(each) => each.clone(),
        RuleReasons::All(all) => BTreeMap::from([("*".to_owned(), all.clone())]),
    };
    (
        serde_json::to_value(&ruling).unwrap_or(Value::Null),
        reasons,
    )
}

fn run_sections(engine: &mut Engine, sections: &[Section]) -> crate::rules::Ruled {
    engine
        .rule(Named::default(), Default::default(), false, sections)
        .expect("a consistent ruling")
}

/// The node files of a contract tree: repository path to bytes.
pub(crate) type Nodes = BTreeMap<String, Vec<u8>>;

/// The node files of the nodes `(directory, node)`; the root node has the directory `""`.
pub(crate) fn nodes_of(tree: &[(&str, Value)]) -> Nodes {
    tree.iter()
        .map(|(dir, node)| {
            let path = if dir.is_empty() {
                ".archkeel.json".to_owned()
            } else {
                format!("{dir}/.archkeel.json")
            };
            (path, node.to_string().into_bytes())
        })
        .collect()
}

/// A contract tree of the structural kinds that the engine decides, hand-written in the shape of the native
/// workspace: a root `native` with the components `facts` and `model` below it.
pub(crate) fn native_contract() -> Nodes {
    let head = json!({"rationale": "Keep the layers apart.", "provenance": ["docs/architecture.md"],
        "decided_by": "architect"});
    let rule = |id: &str, kind: &str, extra: Value| {
        let mut rule = json!({"id": id, "kind": kind});
        for (key, value) in head
            .as_object()
            .into_iter()
            .flatten()
            .chain(extra.as_object().into_iter().flatten())
        {
            rule[key] = value.clone();
        }
        rule
    };
    let mut root = archkeel_contract::testing::node("native");
    root["rules"] = json!([
        rule("NATIVE-REQUIRES-COMPLETE", "complete_requires", json!({})),
        rule(
            "NATIVE-NO-COMPONENT-CYCLES",
            "no_component_cycles",
            json!({})
        ),
        rule(
            "NATIVE-NO-MODULE-CYCLES",
            "no_component_cycles",
            json!({"level": "module"})
        ),
        rule(
            "NATIVE-FACTS-NOT-MODEL",
            "forbidden_dependency",
            json!({"source": "native.archkeel_facts",
            "target": "native.archkeel_model", "include_type_checking": true})
        ),
        rule(
            "NATIVE-EXTERNAL-SYN",
            "external_dependency_scope",
            json!({"dependency": "syn",
            "allowed_sources": ["native.archkeel_facts"]})
        ),
    ]);
    nodes_of(&[
        ("", root),
        ("crates/facts", {
            let mut facts = archkeel_contract::testing::node("facts");
            facts["modules"] = json!(["native.archkeel_facts"]);
            facts
        }),
        ("crates/model", archkeel_contract::testing::node("model")),
    ])
}

/// The node files as a JSON object of path to text: the `contracts` field of a harness request.
pub(crate) fn node_texts(nodes: &Nodes) -> Value {
    Value::Object(
        nodes
            .iter()
            .map(|(path, bytes)| (path.clone(), json!(String::from_utf8_lossy(bytes))))
            .collect(),
    )
}

/// A tree of one root node without rules: the run of the frozen reply passes with a complete scope.
pub(crate) fn no_rules_contract() -> Nodes {
    nodes_of(&[("", archkeel_contract::testing::node("shop"))])
}

/// The number of rules of the native contract, read from the nodes and not pinned.
pub(crate) fn native_rule_count() -> usize {
    native_contract()
        .get(".archkeel.json")
        .and_then(|root| serde_json::from_slice::<Value>(root).ok())
        .map_or(0, |root| root["rules"].as_array().map_or(0, Vec::len))
}

/// The contract of the frozen reply: the shop tree with the nine rules of H-typescript.
pub(crate) fn golden_import_contract() -> Nodes {
    shop_nodes(|_| {})
}

/// The shop tree after `change` edited its nodes (root, `domain`, `data`, `presentation`).
pub(crate) fn shop_nodes(change: impl FnOnce(&mut Vec<(&'static str, Value)>)) -> Nodes {
    let ids = [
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
    let mut tree = shop_with(ids.iter().filter_map(|id| shop_rule(id)).collect());
    change(&mut tree);
    nodes_of(&tree)
}

/// The frozen H-typescript reply (AD-343), with the provenance of a run, compressed.
pub(crate) fn golden_reply() -> Vec<u8> {
    golden_reply_by(None)
}

/// The frozen reply; with `adapter`, the reply names that adapter (another collector).
pub(crate) fn golden_reply_by(adapter: Option<&str>) -> Vec<u8> {
    golden_reply_with(|value| {
        if let Some(adapter) = adapter {
            value["facts"]["adapter"]["name"] = json!(adapter);
        }
    })
}

/// The frozen reply imports no external package, and a PASS of `EXTERNAL-SHOP` needs one import of
/// `@shop/transport` (AD-1048). A copy of the import of `data.remote` names it from an allowed
/// source and leaves every other edge as it was.
fn add_shop_transport(value: &mut Value) {
    let old = value["facts"]["imports"][1]["import_id"].clone();
    let new = json!("IMP_BINDING-00000000000000f1");
    let target = json!({"kind": "external", "package": "@shop/transport", "import_id": new});
    if let Some(sections) = value["facts"]["sections"].as_array_mut() {
        for section in sections.iter_mut().filter(|s| s["name"] == "imports") {
            let Some(records) = section["records"].as_array_mut() else {
                continue;
            };
            if let Some(mut record) = records.iter().find(|r| r["id"] == old).cloned() {
                record["id"] = new.clone();
                record["data"]["target_module"] = json!("vendor.entry");
                record["data"]["target_package"] = json!("@shop/transport");
                let source = record["data"]["source_module"]
                    .as_str()
                    .unwrap_or("")
                    .to_owned();
                record["subjects"] = json!([source, "vendor.entry"]);
                records.push(record);
            }
        }
    }
    if let Some(imports) = value["facts"]["imports"].as_array_mut() {
        imports.push(target);
    }
}

/// The frozen reply after `change` (a caller can write any reply bytes).
pub(crate) fn golden_reply_with(change: impl FnOnce(&mut Value)) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/typescript/h-typescript.json.gz");
    let mut text = String::new();
    if let Ok(file) = std::fs::File::open(path) {
        let _ = GzDecoder::new(file).read_to_string(&mut text);
    }
    let mut value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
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
    add_shop_transport(&mut value);
    change(&mut value);
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    let _ = encoder.write_all(value.to_string().as_bytes());
    encoder.finish().unwrap_or_default()
}

/// The profile of the frozen reply, read from the reply (the sources name no language).
pub(crate) fn golden_profile() -> String {
    archkeel_store::ingest_reply(&golden_reply(), LIMIT).map_or_else(
        |_| String::new(),
        |r| r.reply().facts.profile.as_str().to_owned(),
    )
}

fn ingest(engine: &mut Engine) -> Answer {
    engine.answer(Request::Settings(Settings::new(
        "shop".to_owned(),
        golden_profile(),
        Vec::new(),
    )));
    engine.answer(Request::Ingest {
        reply: golden_reply(),
        inflate_limit: LIMIT,
    })
}

#[test]
fn the_engine_reads_the_rules_of_a_structural_contract() {
    let mut engine = Engine::default();
    let answer = engine.answer(Request::Contract(native_contract()));
    let rules = match answer {
        Answer::Contract(ContractState::Parsed(rules)) => rules,
        other => {
            assert_eq!(format!("{other:?}"), "a parsed native contract");
            return;
        }
    };
    assert_eq!(rules.len(), native_rule_count());
    assert!(rules.contains_key("NATIVE-REQUIRES-COMPLETE"));
    let (frame, reasons) = ruled(&mut engine, Named::default());
    assert_eq!(frame["rules"], json!({}));
    assert_eq!(frame["status"], "UNKNOWN");
    assert_eq!(reasons.len(), native_rule_count());
    // Each kind of the native contract is decided since slice S7: each rule needs the model.
    for (id, reason) in &reasons {
        assert_eq!(
            reason,
            &Reason::MissingInput(Input::Reply).to_string(),
            "{id}"
        );
    }
}

#[test]
fn a_contract_without_rules_is_unknown_and_names_the_contract() {
    let mut engine = Engine::default();
    let contract = shop_nodes(|nodes| nodes[0].1["rules"] = json!([]));
    let _ = engine.answer(Request::Contract(contract));
    let _ = ingest(&mut engine);
    let (frame, reasons) = ruled(&mut engine, Named::default());
    assert_eq!(frame["status"], "UNKNOWN");
    assert_eq!(frame["rules"], json!({}));
    assert_eq!(reasons["*"], "unsupported: contract has no decided rule");
}

/// The H-typescript contract whose forbidden dependency runs from `data` to `domain`: two imports break it. (A v6
/// tree gives every module an owner, so no module can be unowned and a violation of `complete_assignment` cannot
/// be planted; the rule `DOMAIN-NO-DATA` is a violation that holds without a complete scope.)
pub(crate) fn forbidden_contract() -> Nodes {
    shop_nodes(|nodes| {
        let rules = nodes[0].1["rules"].as_array_mut().into_iter().flatten();
        for rule in rules.filter(|rule| rule["id"] == "DOMAIN-NO-DATA") {
            rule["source"] = json!("shop.src.data");
            rule["target"] = json!("shop.src.domain");
        }
    })
}

#[test]
fn the_engine_decides_the_s1_kinds_and_writes_their_violation_rows() {
    let mut engine = Engine::default();
    let _ = engine.answer(Request::Contract(forbidden_contract()));
    let _ = ingest(&mut engine);
    let run = run_sections(&mut engine, &[Section::Violations]);
    let frame = serde_json::to_value(&run.ruling).unwrap();
    assert_eq!(
        frame["rules"]["DOMAIN-NO-DATA"],
        json!(["forbidden_dependency", "FAIL"])
    );
    // The settings name no producer, so the reply counts as one of an external collector: the
    // scope is not complete, and the rule is a decided UNKNOWN with its reason (AD-378).
    assert_eq!(frame["rules"]["LAYOUT"], json!(["root_layout", "UNKNOWN"]));
    assert_eq!(
        frame["explained"]["LAYOUT"],
        "incomplete scope: the reply does not come from the bundled collector, and the collector pin is not verified by the core"
    );
    assert_eq!(frame["violations"]["DOMAIN-NO-DATA"], 2);
    assert_eq!(frame["status"], "FAIL");
    let rows = run
        .sections
        .into_iter()
        .next()
        .and_then(|(_, rows)| rows.ok());
    let rows = rows.unwrap_or_default();
    assert_eq!(rows.len(), 2);
    let typed = crate::dual_run::typed_rows(std::collections::BTreeMap::from([(
        "violations",
        rows.clone(),
    )]));
    assert!(typed.is_ok(), "{:?}", typed.err());
    let kinds: Vec<&Value> = rows.iter().map(|row| &row["kind"]).collect();
    assert_eq!(
        kinds,
        [
            &json!("forbidden_dependency"),
            &json!("forbidden_dependency")
        ]
    );
    assert!(rows
        .iter()
        .all(|row| row["rule_ids"] == json!(["DOMAIN-NO-DATA"])
            && row["evidence_class"] == "VIOLATION"));
    let subjects: Vec<&Value> = rows.iter().map(|row| &row["subjects"]).collect();
    assert!(subjects.iter().all(|row| row[0]
        .as_str()
        .is_some_and(|name| name.starts_with("shop.src.data."))));
}

#[test]
fn a_contract_with_declarations_parses_in_the_core() {
    let mut engine = Engine::default();
    let mut root = archkeel_contract::testing::node("shop");
    root["declarations"] = json!({});
    let answer = engine.answer(Request::Contract(nodes_of(&[("", root)])));
    assert!(
        matches!(answer, Answer::Contract(ContractState::Parsed(_))),
        "{answer:?}"
    );
}

#[test]
fn the_engine_ingests_a_reply_and_each_section_has_rows_or_names_its_slice() {
    let mut engine = Engine::default();
    let _ = engine.answer(Request::Contract(native_contract()));
    assert!(matches!(ingest(&mut engine), Answer::Reply(ReplyState::Ingested(files)) if files > 0));
    let rows = run_sections(&mut engine, Section::ALL).sections;
    assert_eq!(rows.len(), Section::ALL.len());
    // Each row that the builders write is a row of a typed kind (AD-600).
    let (found, _) = archkeel_report::split_sections(rows.clone());
    let typed = crate::dual_run::typed_rows(found);
    assert!(typed.is_ok(), "{:?}", typed.err());
    for (section, rows) in rows {
        if section == Section::Violations {
            // The rows of the decided kinds; the native contract finds no violation here.
            assert!(rows.is_ok_and(|rows| rows.is_empty()));
            continue;
        }
        if section.is_topology() {
            // The rows of slice S3; the golden reply has no cycle.
            let empty = section == Section::Cycles;
            assert!(
                rows.is_ok_and(|rows| rows.is_empty() == empty),
                "{section:?}"
            );
            continue;
        }
        assert_eq!(rows.err(), Some(section.unavailable()));
    }
}

#[test]
fn a_run_derives_its_model_one_time_until_an_input_changes() {
    let mut engine = Engine::default();
    let _ = engine.answer(Request::Contract(native_contract()));
    let _ = ingest(&mut engine);
    assert_eq!(engine.derivations(), 0);
    let _ = run_sections(&mut engine, &[Section::Modules, Section::Violations]);
    let _ = run_sections(&mut engine, &[Section::DependencyEdges]);
    assert_eq!(engine.derivations(), 1);
    // A new contract drops the derivation, so the next request derives again.
    let _ = engine.answer(Request::Contract(native_contract()));
    let _ = run_sections(&mut engine, &[]);
    assert_eq!(engine.derivations(), 2);
}

#[test]
fn a_module_outside_the_namespace_refuses_the_four_sections_of_slice_s3() {
    let mut engine = Engine::default();
    let _ = ingest(&mut engine);
    let _ = engine.answer(Request::Settings(Settings::new(
        "elsewhere".to_owned(),
        golden_profile(),
        Vec::new(),
    )));
    let owned = vec![
        Section::DependencyEdges,
        Section::Modules,
        Section::Packages,
        Section::Cycles,
    ];
    let rows = run_sections(&mut engine, &owned).sections;
    assert_eq!(rows.len(), 4);
    for (section, rows) in rows {
        let text = rows
            .err()
            .map(|reason| reason.to_string())
            .unwrap_or_default();
        assert!(
            text.starts_with("refused settings: "),
            "{section:?}: {text}"
        );
        assert!(
            text.contains("outside the namespace"),
            "{section:?}: {text}"
        );
    }
}

#[test]
fn new_settings_or_a_new_reply_drop_the_cached_model() {
    let mut engine = Engine::default();
    let _ = engine.answer(Request::Contract(native_contract()));
    let _ = ingest(&mut engine);
    let _ = run_sections(&mut engine, &[]);
    assert_eq!(engine.derivations(), 1);
    let _ = engine.answer(Request::Settings(Settings::new(
        "shop".to_owned(),
        golden_profile(),
        Vec::new(),
    )));
    let _ = run_sections(&mut engine, &[]);
    assert_eq!(engine.derivations(), 2);
    let _ = engine.answer(Request::Ingest {
        reply: golden_reply(),
        inflate_limit: LIMIT,
    });
    let _ = run_sections(&mut engine, &[Section::Modules]);
    assert_eq!(engine.derivations(), 3);
}

#[test]
fn a_section_named_twice_has_its_rows_built_once() {
    let mut engine = Engine::default();
    let _ = engine.answer(Request::Contract(native_contract()));
    let _ = ingest(&mut engine);
    let repeated = vec![Section::Cycles, Section::Modules, Section::Cycles];
    let rows = run_sections(&mut engine, &repeated).sections;
    let sections: Vec<Section> = rows.iter().map(|(section, _)| *section).collect();
    assert_eq!(sections, [Section::Cycles, Section::Modules]);
}

#[test]
fn a_reply_that_is_not_compressed_is_refused_by_the_store() {
    let mut engine = Engine::default();
    let answer = engine.answer(Request::Ingest {
        reply: b"{}".to_vec(),
        inflate_limit: LIMIT,
    });
    assert!(
        matches!(answer, Answer::Reply(ReplyState::Refused(message)) if message.contains("compressed"))
    );
}

#[test]
fn the_report_is_unsupported_until_slice_0d() {
    let answer = Engine::default().answer(Request::Report);
    assert!(matches!(
        answer,
        Answer::Report(Reason::Unsupported(Unsupported::Report))
    ));
}

#[test]
fn a_section_without_a_contract_or_a_reply_names_the_missing_input() {
    let mut engine = Engine::default();
    let rows = run_sections(&mut engine, &[Section::Metrics]).sections;
    assert_eq!(
        rows,
        vec![(
            Section::Metrics,
            Err("missing input: no valid contract".to_owned())
        )],
    );
    // A section of slice S3 needs only the reply part of the model: it names the reply.
    let rows = run_sections(&mut engine, &[Section::Modules]).sections;
    assert_eq!(
        rows,
        vec![(
            Section::Modules,
            Err("missing input: no valid collector reply".to_owned())
        )],
    );
    let _ = engine.answer(Request::Contract(native_contract()));
    let rows = run_sections(&mut engine, &[Section::Metrics]).sections;
    assert_eq!(
        rows,
        vec![(
            Section::Metrics,
            Err("missing input: no valid collector reply".to_owned())
        )],
    );
}

#[test]
fn the_uml_target_of_a_contract_is_an_unknown_row_with_its_cause() {
    let mut engine = Engine::default();
    let mut root = archkeel_contract::testing::node("shop");
    root["declarations"] = json!({"uml": {"schema_version": "1.1.0"}});
    let _ = engine.answer(Request::Contract(nodes_of(&[("", root)])));
    let row = crate::contract::uml_row(engine.usable(), ".archkeel.json");
    let row = row.map(|(id, target)| match target {
        archkeel_model::UmlTarget::Gap(gap) => format!("{id}: {}", Reason::Uml(gap)),
        archkeel_model::UmlTarget::Compare(_) => format!("{id}: compared"),
    });
    assert_eq!(
        row.as_deref(),
        Some("UML-TARGET-c8154f2f7ddaf14c: the UML target: it declares no entity, relationship or scope")
    );
}

/// A system run joins its parts; two parts that hold the same modules cannot be joined, and the run is refused by name
/// instead of keeping the first part alone.
#[test]
fn two_parts_that_hold_the_same_modules_are_refused_by_name_and_never_reduced_to_one() {
    let mut engine = Engine::default();
    let _ = engine.answer(Request::Contract(native_contract()));
    let _ = ingest(&mut engine);
    assert!(engine.inputs().1.is_ok(), "one part derives alone");
    let reply = archkeel_store::ingest_reply(&golden_reply(), LIMIT).expect("the golden reply");
    let settings = Settings::new("shop".to_owned(), golden_profile(), Vec::new());
    engine.add_part(reply, settings);
    let refused = engine.inputs().1.expect_err("the join is refused");
    assert!(
        refused.to_string().contains("cannot be joined"),
        "{refused}"
    );
    assert!(refused.to_string().contains("DuplicateModule"), "{refused}");
}
