// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Recorded construct facts against the Python matching oracle. Only the Python test starts this.

use std::collections::BTreeSet;

use archkeel_admission::Ingested;
use archkeel_contract::Rule;
use archkeel_model::{Producer, Settings};
use serde_json::{json, Value};

fn recorded(case: &Value) -> Result<Ingested, String> {
    let reply = serde_json::from_value(json!({
        "protocol_version": "15.0.0",
        "provider_sources": [],
        "facts": case["facts"],
    }))
    .map_err(|err| err.to_string())?;
    archkeel_admission::ingest_typed(reply)
}

#[test]
#[ignore = "the Python test supplies the frozen facts and reference rows"]
fn replay_frozen_construct_matching() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::var("ARCHKEEL_CONSTRUCT_REPLAY")?;
    let cases: Vec<Value> = serde_json::from_slice(&std::fs::read(path)?)?;
    let mut count = 0;
    for case in cases {
        let root =
            archkeel_contract::testing::root_node_of_rules_and_declarations(&case["contract"]);
        let contract = archkeel_contract::testing::tree(&[("", root)])?
            .comparison()
            .clone();
        let reply = recorded(&case)?;
        let namespace = case["namespace"].as_str().ok_or("no namespace")?;
        let settings = Settings::new(
            namespace.to_owned(),
            Some(reply.reply().facts.analysis_capabilities()),
            vec![],
        )
        .with_producer(Producer::Trusted);
        let model =
            crate::tests::derive_model(&contract, &reply, settings).map_err(|r| r.to_string())?;
        let rule = contract.rules().first().ok_or("no replay rule")?;
        let Rule::ForbiddenConstruct(rule) = rule else {
            return Err("wrong rule".into());
        };
        let assessment = crate::construct_match::assess(&model, rule);
        assert_eq!(assessment.matching_hold, None);
        let actual: BTreeSet<&str> = assessment
            .matched
            .iter()
            .filter(|m| m.known)
            .map(|m| m.site.id.as_str())
            .collect();
        let expected: BTreeSet<&str> = case["expected"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["evidence_class"] == "VIOLATION")
            .flat_map(|r| r["fact_ids"].as_array().into_iter().flatten())
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(actual, expected, "{}", case["name"]);
        count += 1;
    }
    assert!(count >= 16, "the replay must cover each construct");
    println!("frozen construct matching: {count} cases equal Python");
    Ok(())
}
