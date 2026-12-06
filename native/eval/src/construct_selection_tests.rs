// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::Rule;
use archkeel_model::{Model, Producer, Reason, Settings};
use serde_json::{json, Value};

use crate::tests::{contract, reply_or_refusal};

const OWNER: &str = "shop.src.data.local_x2e_ts";

fn model(
    options: Value,
    change: impl FnOnce(&mut Value),
) -> Result<Model, Box<dyn std::error::Error>> {
    let options = options.as_object().ok_or("no options")?;
    let contract = contract(|contract| {
        contract["schema_version"] = json!("3.14.0");
        contract["declarations"] = json!({});
        contract["rules"] = json!([{"id": "CONSTRUCT", "kind": "forbidden_construct", "source": "shop",
            "constructs": ["assert"], "rationale": "r", "provenance": ["p"], "decided_by": "architect"}]);
        for (key, value) in options {
            contract["rules"][0][key] = value.clone();
        }
    }).ok_or("partial contract")?;
    let reply = reply_or_refusal(|reply| {
        let facts = &mut reply["facts"];
        facts["capabilities"]["constructs"] = json!([{"name": "assert", "status": "supported"}]);
        change(reply);
        let facts = &mut reply["facts"];
        let sections: Vec<_> = facts["sections"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|section| section["name"].clone())
            .collect();
        let constructs: Vec<_> = facts["capabilities"]["constructs"].as_array().into_iter().flatten()
            .map(|capability| json!({"name": capability["name"], "statuses": [capability["status"]]}))
            .collect();
        facts["capabilities"]["sections"] = json!(sections);
        facts["validation"]["registered"] = json!([{
            "sections": sections, "optional_sections": [],
            "features": facts["capabilities"]["resolution_features"], "optional_features": [],
            "constructs": constructs
        }]);
    })?;
    let profile = reply.reply().facts.profile.as_str().to_owned();
    let settings =
        Settings::new("shop".to_owned(), profile, vec![]).with_producer(Producer::Trusted);
    Model::derive(&contract, &reply, settings).map_err(|r| r.to_string().into())
}

#[derive(Debug)]
enum Evidence {
    Match,
    Covered,
    Held(Reason),
}

#[test]
fn an_unmeasured_construct_does_not_hide_an_independent_selector_hold(
) -> Result<(), Box<dyn std::error::Error>> {
    let model = model(
        json!({
            "constructs": ["string_literal_compare"],
            "selector": {"receiver": "shop.Connection", "member": "backend",
                         "role": "equality", "literal": "forbidden"},
        }),
        |reply| {
            reply["facts"]["sections"]
                .as_array_mut()
                .unwrap()
                .retain(|section| section["name"] != "constructs");
            add_gap(reply);
        },
    )?;
    let outcomes = crate::evaluate(&model, None);
    let holds = outcomes[0].result().holds();
    for reason in [
        "the construct record section is not measured",
        "the selector inventory is not complete",
    ] {
        assert!(
            holds.contains(&archkeel_model::Cause::Receipt(reason).into()),
            "{holds:?}"
        );
    }
    Ok(())
}

fn observe(model: &Model) -> Result<Evidence, String> {
    let rule = model.contract().rules().first().ok_or("no rule")?;
    let Rule::ForbiddenConstruct(construct) = rule else {
        return Err("wrong rule".to_owned());
    };
    let assessment = crate::construct_match::assess(model, construct);
    if assessment.matched.iter().any(|m| m.known) {
        return Ok(Evidence::Match);
    }
    if let Some(reason) = assessment.matching_hold {
        return Ok(Evidence::Held(reason));
    }
    Ok(assessment
        .holds
        .into_iter()
        .next()
        .map_or(Evidence::Covered, Evidence::Held))
}

fn record(reply: &mut Value, kind: &str, data: Value) {
    let evidence = reply["facts"]["files"][0]["evidence_id"].clone();
    let entry = json!({"id": "CONSTRUCT-site", "evidence_class": "FACT", "area": "constructs",
        "kind": kind, "title": "original", "subjects": [OWNER], "evidence_ids": [evidence],
        "fact_ids": [], "rule_ids": [], "provenance": [], "data": data});
    for section in reply["facts"]["sections"]
        .as_array_mut()
        .into_iter()
        .flatten()
    {
        if section["name"] == "constructs" {
            section["records"] = json!([entry.clone()]);
        }
    }
}

#[test]
fn complete_absence_passes_only_through_the_scope_proof() -> Result<(), Box<dyn std::error::Error>>
{
    let model = model(json!({}), |_| {})?;
    assert!(matches!(observe(&model)?, Evidence::Covered));
    let missing = self::model(json!({"source": "absent"}), |_| {})?;
    assert!(matches!(observe(&missing)?, Evidence::Held(reason)
        if reason.to_string().contains("selects no module")));
    Ok(())
}

#[test]
fn a_signal_payload_cannot_change_the_record_kind() -> Result<(), Box<dyn std::error::Error>> {
    let allowance =
        json!({"qualified_name": OWNER, "line": 17, "statement": "x = call()", "tag": "arg-type"});
    for (kind, signal, construct) in [
        ("type_ignore", "cast_call", "type_ignore"),
        ("cast_call", "type_ignore", "cast"),
    ] {
        let result = model(
            json!({"constructs": [construct], "allowed_type_ignores": [allowance]}),
            |v| {
                v["facts"]["capabilities"]["constructs"] =
                    json!([{"name": construct, "status": "decided"}]);
                let evidence = v["facts"]["files"][0]["evidence_id"].clone();
                let mut data = if kind == "cast_call" {
                    allowance.clone()
                } else {
                    json!({})
                };
                data["signal"] = json!(signal);
                data["owner"] = json!(OWNER);
                let record = json!({"id": "SIGNAL-mismatch", "evidence_class": "FACT", "area": "type_architecture",
                "kind": kind, "title": "mismatched signal", "subjects": [OWNER], "evidence_ids": [evidence],
                "fact_ids": [], "rule_ids": [], "provenance": [], "data": data});
                if let Some(sections) = v["facts"]["sections"].as_array_mut() {
                    sections.push(json!({"name": "typing_signals", "records": [record]}));
                }
            },
        );
        assert!(
            result.err().is_some_and(|err| err
                .to_string()
                .contains("typing-signal kind disagrees with payload signal")),
            "{kind}/{signal}"
        );
    }
    Ok(())
}

#[test]
fn exact_and_prefix_exemptions_have_pass_fail_and_unknown_cases(
) -> Result<(), Box<dyn std::error::Error>> {
    for key in ["allowed_sources", "exact_sources"] {
        for (exemption, pass) in [
            (OWNER.to_owned(), true),
            (format!("{OWNER}.neighbor"), false),
        ] {
            let model = model(json!({key: [exemption]}), |v| {
                record(
                    v,
                    "assert_statement",
                    json!({"owner": OWNER, "construct": "assert"}),
                );
            })?;
            let evidence = observe(&model)?;
            assert_eq!(
                matches!(evidence, Evidence::Covered),
                pass,
                "{key} {evidence:?}"
            );
            assert_eq!(matches!(evidence, Evidence::Match), !pass);
        }
        let incomplete = model(json!({key: [OWNER]}), |v| {
            record(
                v,
                "assert_statement",
                json!({"owner": OWNER, "construct": "assert"}),
            );
            add_gap(v);
        })?;
        assert!(!incomplete.graph().incomplete().is_empty());
        assert!(!matches!(observe(&incomplete)?, Evidence::Match));
    }
    Ok(())
}

#[test]
fn each_selector_role_matches_identity_and_never_passes_an_empty_inventory(
) -> Result<(), Box<dyn std::error::Error>> {
    for role in [
        "equality",
        "match",
        "read",
        "write",
        "call",
        "reflect",
        "constructor",
        "type_probe",
        "membership",
        "startswith",
        "endswith",
    ] {
        let literal_role = matches!(
            role,
            "equality" | "match" | "membership" | "startswith" | "endswith"
        );
        let member = if matches!(role, "constructor" | "type_probe") {
            Value::Null
        } else {
            json!("backend")
        };
        let mut selector = json!({"receiver": "shop.Connection", "member": member, "role": role});
        if literal_role {
            selector["literal"] = json!("forbidden");
        }
        let options = json!({"constructs": ["string_literal_compare"], "selector": selector});
        for (literal, expected) in [
            ("forbidden", "FAIL"),
            ("other", if literal_role { "PASS" } else { "FAIL" }),
        ] {
            let actual = selector_site(
                &options,
                json!({"construct": "selector", "owner": OWNER,
                    "selector_role": role, "receiver_type": "shop.Connection", "member": member,
                    "literal": if literal_role {json!(literal)} else {Value::Null}, "status": "decided",
                    "operation": "compare", "receiver_binding": null, "receiver_parameter": null}),
            )?;
            assert_eq!(actual, (expected == "FAIL").then_some(true), "{role}");
        }
        let empty = model(options, |_| {})?;
        assert!(matches!(observe(&empty)?, Evidence::Held(_)));
    }
    Ok(())
}

#[test]
fn a_selector_receipt_needs_admitted_selector_evidence() -> Result<(), Box<dyn std::error::Error>> {
    let options = json!({"constructs": ["string_literal_compare"], "selector": {
        "receiver": "shop.Connection", "member": "backend", "role": "equality", "literal": "forbidden"}});
    for status in ["partial", "unsupported", "decided", "supported"] {
        let model = model(options.clone(), |reply| {
            reply["facts"]["capabilities"]["constructs"] =
                json!([{"name": "string_literal_compare", "status": status}]);
        })?;
        let evidence = observe(&model)?;
        assert!(
            matches!(evidence, Evidence::Held(_)),
            "{status} {evidence:?}"
        );
    }
    Ok(())
}

#[test]
fn type_ignore_allowances_bind_each_field_and_cannot_hide_an_unread_file(
) -> Result<(), Box<dyn std::error::Error>> {
    let allowance =
        json!({"qualified_name": OWNER, "line": 17, "statement": "x = call()", "tag": "arg-type"});
    for field in [
        None,
        Some("qualified_name"),
        Some("line"),
        Some("statement"),
        Some("tag"),
    ] {
        let model = model(
            json!({"constructs": ["type_ignore"], "allowed_type_ignores": [allowance]}),
            |v| {
                v["facts"]["capabilities"]["constructs"] =
                    json!([{"name": "type_ignore", "status": "supported"}]);
                let evidence = v["facts"]["files"][0]["evidence_id"].clone();
                let mut data = allowance.clone();
                data["owner"] = json!(OWNER);
                data["signal"] = json!("type_ignore");
                if let Some(field) = field {
                    data[field] = different(field);
                }
                let record = json!({"id": "SIGNAL-ignore", "evidence_class": "FACT", "area": "type_architecture",
                "kind": "type_ignore", "title": "ignore", "subjects": [OWNER], "evidence_ids": [evidence],
                "fact_ids": [], "rule_ids": [], "provenance": [], "data": data});
                if let Some(sections) = v["facts"]["sections"].as_array_mut() {
                    sections.push(json!({"name": "typing_signals", "records": [record]}));
                }
            },
        )?;
        let evidence = observe(&model)?;
        assert_eq!(
            matches!(evidence, Evidence::Covered),
            field.is_none(),
            "{field:?} {evidence:?}"
        );
        assert_eq!(matches!(evidence, Evidence::Match), field.is_some());
    }
    let unknown = model(
        json!({"constructs": ["type_ignore"], "allowed_type_ignores": [allowance]}),
        |v| {
            v["facts"]["capabilities"]["constructs"] =
                json!([{"name": "type_ignore", "status": "decided"}]);
            if let Some(sections) = v["facts"]["sections"].as_array_mut() {
                sections.push(json!({"name": "typing_signals", "records": []}));
            }
            add_gap(v);
        },
    )?;
    assert!(!unknown.graph().incomplete().is_empty());
    assert!(!matches!(observe(&unknown)?, Evidence::Match));
    Ok(())
}

fn different(field: &str) -> Value {
    match field {
        "line" => json!(18),
        "qualified_name" => json!(format!("{OWNER}.different")),
        _ => json!("different"),
    }
}

fn add_gap(reply: &mut Value) {
    let gap = json!({"id": "UNKNOWN-gap", "evidence_class": "UNKNOWN", "area": "source",
        "kind": "collection_gap", "title": "unread file", "subjects": [OWNER],
        "evidence_ids": [], "fact_ids": [], "rule_ids": [], "provenance": [],
        "data": {"reason": "unread file", "module": OWNER}});
    reply["facts"]["coverage"]["full_scope"] = json!(false);
    reply["facts"]["coverage"]["gaps"] = json!([gap.clone()]);
    reply["facts"]["sections"][1]["records"] = json!([gap]);
}

fn selector_site(options: &Value, data: Value) -> Result<Option<bool>, Box<dyn std::error::Error>> {
    let model = model(options.clone(), |_| {})?;
    let Some(Rule::ForbiddenConstruct(rule)) = model.contract().rules().first() else {
        return Err("wrong rule".into());
    };
    let selector = rule.selector().as_ref().ok_or("missing selector")?;
    let data = serde_json::from_value(data)?;
    Ok(crate::construct_match::selector_match(selector, &data).0)
}

#[test]
fn selectors_with_wrong_or_missing_identity_are_unknown() -> Result<(), Box<dyn std::error::Error>>
{
    let options = json!({"constructs": ["string_literal_compare"], "selector": {
        "receiver": "shop.Connection", "member": "backend", "role": "equality", "literal": "forbidden"}});
    for (role, receiver, status, literal, expected) in [
        (
            "equality",
            Some("other.Connection"),
            "decided",
            Some("forbidden"),
            None,
        ),
        (
            "match",
            Some("shop.Connection"),
            "decided",
            Some("forbidden"),
            None,
        ),
        ("equality", None, "unknown", Some("forbidden"), Some(false)),
        (
            "equality",
            Some("shop.Connection"),
            "decided",
            None,
            Some(false),
        ),
    ] {
        let actual = selector_site(
            &options,
            json!({"construct": "selector", "owner": OWNER,
                "selector_role": role, "receiver_type": receiver, "member": "backend", "literal": literal,
                "status": status, "operation": "compare", "receiver_binding": null, "receiver_parameter": null}),
        )?;
        assert_eq!(actual, expected, "{role} {receiver:?}");
    }
    Ok(())
}

#[test]
fn actual_symbol_subjects_do_not_widen_to_the_containing_module(
) -> Result<(), Box<dyn std::error::Error>> {
    let owner = "shop.src.presentation.page_x2e_ts.page";
    let present = model(json!({"source": owner}), |_| {})?;
    assert!(matches!(observe(&present)?, Evidence::Covered));
    let missing = model(json!({"source": format!("{owner}.missing")}), |_| {})?;
    assert!(matches!(observe(&missing)?, Evidence::Held(_)));
    let not_selected = model(json!({"source": owner}), |v| {
        record(
            v,
            "assert_statement",
            json!({"owner": OWNER, "construct": "assert"}),
        );
    })?;
    assert!(matches!(observe(&not_selected)?, Evidence::Covered));
    Ok(())
}
