// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The model fixtures used by the live ruling tests.

use std::io::{Read, Write};

use archkeel_contract::testing::{shop_rule, shop_with, tree};
use archkeel_contract::Contract;
use archkeel_model::{Graph, Model, Producer, Reason, Settings, UmlTarget};
use flate2::read::GzDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde_json::{json, Value};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");

pub(crate) fn read_json(path: &str) -> Value {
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

/// The shop contract with only the rules `keep`.
pub(crate) fn contract(keep: &[&str]) -> Contract {
    parsed(keep, Vec::new()).unwrap()
}

/// The shop contract with only the rules `keep`, then the rules `extra`.
pub(crate) fn parsed(keep: &[&str], extra: Vec<Value>) -> Option<Contract> {
    let rules = keep
        .iter()
        .filter_map(|id| shop_rule(id))
        .chain(extra)
        .collect();
    tree(&shop_with(rules))
        .ok()
        .map(|tree| tree.comparison().clone())
}

/// The H-typescript reply as admission accepts it.
pub(crate) fn reply() -> archkeel_admission::Ingested {
    reply_with(|_| {})
}

/// The H-typescript reply after `change`.
pub(crate) fn reply_with(change: impl FnOnce(&mut Value)) -> archkeel_admission::Ingested {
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
        "../../../../../../tests/golden/typescript/validation.json"
    ))
    .unwrap_or_default();
    value["provider_sources"] = json!([]);
    change(&mut value);
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(value.to_string().as_bytes()).unwrap();
    archkeel_admission::ingest_reply(&encoder.finish().unwrap(), 1 << 30).unwrap()
}

/// A model of the contract; `trusted` false gives the cause `Producer`, an incomplete scope.
pub(crate) fn model(contract: &Contract, trusted: bool) -> Model {
    model_of(contract, &reply(), trusted)
}

pub(crate) fn model_of(
    contract: &Contract,
    reply: &archkeel_admission::Ingested,
    trusted: bool,
) -> Model {
    let profile = reply.reply().facts.profile.as_str().to_owned();
    // The scan roots are part of the settings: without them no rule can state its coverage (#2522).
    let settings =
        Settings::new("shop".to_owned(), profile, Vec::new()).with_roots(vec!["src".to_owned()]);
    let settings = if trusted {
        settings.with_producer(Producer::Trusted)
    } else {
        settings
    };
    Model::of_directories(
        contract,
        Graph::derive_for(
            reply,
            settings,
            &archkeel_model::Needs::default(),
            archkeel_model::TrojanHorses::default(),
        )
        .unwrap(),
        archkeel_eval::static_serving(contract),
    )
    .unwrap()
}

/// Point the first import of `shop.src.domain` at the undeclared package `transport.client`
/// (the `retarget` of `eval/src/external_tests.rs`).
pub(crate) fn undeclared_import(value: &mut Value) {
    let id = value["facts"]["imports"][3]["import_id"].clone();
    value["facts"]["imports"][3] =
        json!({"kind": "external", "package": "transport.client", "import_id": id.clone()});
    let Some(sections) = value["facts"]["sections"].as_array_mut() else {
        return;
    };
    for section in sections.iter_mut().filter(|s| s["name"] == "imports") {
        let Some(records) = section["records"].as_array_mut() else {
            continue;
        };
        for record in records.iter_mut().filter(|r| r["id"] == id) {
            record["data"]["target_module"] = json!("vendor.entry");
            record["data"]["target_package"] = json!("transport.client");
            let source = record["data"]["source_module"]
                .as_str()
                .unwrap_or("")
                .to_owned();
            let mut subjects = vec![source, "vendor.entry".to_owned()];
            subjects.sort();
            record["subjects"] = json!(subjects);
        }
    }
}
use crate::{build_error::BuildError, render_ruling, Named, Ruling};

pub(crate) fn rule(model: Result<&Model, &Reason>, named: Named) -> Result<Ruling, BuildError> {
    rule_with(model, None, None, named)
}

pub(crate) fn rule_with(
    model: Result<&Model, &Reason>,
    hold: Option<&Reason>,
    uml: Option<(String, UmlTarget)>,
    named: Named,
) -> Result<Ruling, BuildError> {
    let rows = archkeel_eval::evaluate_verification(archkeel_eval::VerificationRequest {
        model: model.map_err(|reason| (reason, None)),
        tree_hold: hold,
        test_scope: None,
        uml: uml.as_ref().map(|(id, target)| (id.clone(), target)),
        fixed: named.fixed_runtime_load.as_ref(),
        window_reviews: None,
    });
    let evaluated = archkeel_eval::decide_run(archkeel_eval::RunDecisionRequest {
        rows,
        model,
        contract_gap: named.contract.is_some(),
        named_checks: &named.rules,
        test_scope: None,
    })
    .expect("passing fixtures have a run proof");
    render_ruling(model.ok(), named, &evaluated, false).map(|(ruling, _)| ruling)
}
