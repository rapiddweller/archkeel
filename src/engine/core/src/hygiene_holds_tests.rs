// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! S6a: what a marker-6 contract declares and no check reads is a named UNKNOWN, one for each capability.

use std::collections::BTreeMap;

use archkeel_contract::policy::{assemble_directory_tree, ReadFailure, TreeReader};
use archkeel_model::{Input, Reason, Unsupported};
use serde_json::{json, Value};

use super::check;
use crate::contract::{usable_of_tree, Usable};
use crate::provenance::Documents;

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

fn usable(core: Value, eval: Value) -> Usable {
    let files = [(".archkeel.json", core), ("eval/.archkeel.json", eval)];
    let repo = Repo(
        files
            .into_iter()
            .map(|(path, value)| (path.to_owned(), value.to_string().into_bytes()))
            .collect(),
    );
    usable_of_tree(&assemble_directory_tree(&repo).expect("the tree assembles"))
}

fn eval_with_signature() -> Value {
    let mut eval = node("eval");
    eval["provides"] = json!([{"id": "verdicts", "operations": [{"name": "decide", "binding": "archkeel_eval:decide",
        "signature": {"parameters": [], "returns": "bool"}}]}]);
    eval
}

fn core_requiring_eval(obligation: bool) -> Value {
    let mut core = node("core");
    let mut grant = json!({"component": "eval", "rationale": "Ask for a verdict.", "through": ["verdicts.decide"]});
    if obligation {
        grant["obligation"] = json!("required");
    }
    core["requires"] = json!([grant]);
    core
}

/// The rows that a hold made: the other rows of a run without a model are not the subject here.
fn hold_rows(usable: &Usable) -> Vec<String> {
    found(usable)
        .rules
        .into_keys()
        .filter(|key| {
            ["X9", "S8", "S6", "S4"]
                .iter()
                .any(|code| key.starts_with(&format!("hygiene:{code} ")))
        })
        .collect()
}

fn found(usable: &Usable) -> super::Found {
    check(
        &Documents::of(&[]),
        Some(usable),
        Err(Reason::MissingInput(Input::Reply)),
        &["app".to_owned()],
        &[],
        ".archkeel.json",
    )
}

#[test]
fn an_obligation_and_a_signature_each_give_a_named_unknown() {
    let held = usable(core_requiring_eval(true), eval_with_signature());
    assert_eq!(hold_rows(&held).len(), 2);
    let found = found(&held);
    for capability in ["X9 obligation", "S8 signature conformity"] {
        let reason = found
            .rules
            .get(&format!("hygiene:{capability}:.archkeel.json"));
        assert!(
            matches!(reason, Some(Reason::Unsupported(Unsupported::Hygiene(codes))) if *codes == capability),
            "{capability}: {:?}",
            found.rules.keys().collect::<Vec<_>>()
        );
    }
}

#[test]
fn mutation_without_the_gap_the_obligation_would_pass_silently() {
    let mut held = usable(core_requiring_eval(true), eval_with_signature());
    held.holds.clear();
    assert!(
        hold_rows(&held).is_empty(),
        "the named UNKNOWN comes only from the hold"
    );
}

#[test]
fn a_contract_without_a_held_field_adds_nothing() {
    let mut eval = node("eval");
    eval["provides"] = json!([{"id": "verdicts", "operations": [{"name": "decide", "binding": "archkeel_eval:decide"}]}]);
    let plain = usable(core_requiring_eval(false), eval);
    assert!(plain.holds.is_empty());
    assert!(hold_rows(&plain).is_empty());
}

#[test]
fn a_real_obligation_document_gives_exactly_one_named_unknown_with_its_reason_text() {
    // The document as it lies in the repository: bytes in, tree, `usable_of_tree`, `hygiene::check`.
    let mut eval = node("eval");
    eval["provides"] = json!([{"id": "verdicts", "operations": [{"name": "decide", "binding": "archkeel_eval:decide"}]}]);
    let usable = usable(core_requiring_eval(true), eval);
    assert_eq!(usable.holds.len(), 1);
    assert_eq!(hold_rows(&usable), ["hygiene:X9 obligation:.archkeel.json"]);
    let found = found(&usable);
    assert_eq!(
        found.rules["hygiene:X9 obligation:.archkeel.json"].to_string(),
        "unsupported: the contract hygiene checks X9 obligation: the active checks do not cover all declarations"
    );
}

fn signature_rule() -> Value {
    json!({"id": "SIG", "kind": "signature_conformity",
           "rationale": "A declared signature agrees with the measured one.",
           "provenance": ["docs/architecture.md"], "decided_by": "architect"})
}

#[test]
fn an_active_method_cannot_retire_a_planned_interface_signature() {
    let mut core = node("core");
    core["rules"] = json!([signature_rule()]);
    let mut eval = eval_with_signature();
    let method = eval["provides"][0]["operations"][0].clone();
    eval["types"] = json!([{"kind":"opaque","name":"verdicts","methods":[method]}]);
    assert!(hold_rows(&usable(core.clone(), eval.clone())).is_empty());
    eval["provides"][0]["operations"][0]["lifecycle"] = json!("planned");
    assert_eq!(
        hold_rows(&usable(core, eval)),
        ["hygiene:S8 signature conformity:.archkeel.json"]
    );
}

#[test]
fn signature_conformity_retires_signature_and_async_holds_for_typed_operations() {
    let mut core = core_requiring_eval(false);
    core["rules"] = json!([signature_rule()]);
    let mut eval = eval_with_signature();
    eval["provides"][0]["operations"][0]["async"] = json!(true);
    let usable = usable(core, eval);
    assert!(hold_rows(&usable).is_empty(), "{:?}", usable.holds);
}

#[test]
fn signature_conformity_keeps_s8_hold_for_errors_and_uncovered_async_operations() {
    let mut core = core_requiring_eval(false);
    core["rules"] = json!([signature_rule()]);

    let mut with_errors = eval_with_signature();
    with_errors["provides"][0]["operations"][0]["async"] = json!(true);
    with_errors["provides"][0]["operations"][0]["errors"] = json!(["text"]);
    let held_errors = usable(core.clone(), with_errors);
    assert_eq!(
        hold_rows(&held_errors),
        ["hygiene:S8 signature conformity:.archkeel.json"]
    );

    let mut with_uncovered_async = eval_with_signature();
    with_uncovered_async["provides"][0]["operations"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name": "ping", "binding": "archkeel_eval:ping", "async": true}));
    let held_async = usable(core, with_uncovered_async);
    assert_eq!(
        hold_rows(&held_async),
        ["hygiene:S8 signature conformity:.archkeel.json"]
    );
}

/// CE2/CE3: an `opaque` type on a consumed provider holds `S8 member conformity` (UNKNOWN, never PASS).
/// Negative control: an `opaque` type with no consumer grant adds no member-conformity hold.
#[test]
fn opaque_type_with_consumer_grant_emits_s8_member_conformity_hold() {
    let mut eval = node("eval");
    eval["provides"] = json!([{"id": "verdicts", "operations": [{"name": "decide", "binding": "archkeel_eval:decide"}]}]);
    eval["types"] =
        json!([{"kind": "opaque", "name": "Receipt", "binding": "archkeel_eval:Receipt"}]);

    let consumed = usable(core_requiring_eval(false), eval.clone());
    assert_eq!(
        hold_rows(&consumed),
        ["hygiene:S8 member conformity:.archkeel.json"]
    );
    let reason = &found(&consumed).rules["hygiene:S8 member conformity:.archkeel.json"];
    assert!(
        matches!(reason, Reason::Unsupported(Unsupported::Hygiene(codes)) if *codes == "S8 member conformity"),
        "{reason:?}"
    );

    let unconsumed = usable(node("core"), eval);
    assert!(hold_rows(&unconsumed).is_empty(), "{:?}", unconsumed.holds);
}

fn requires_rule() -> Value {
    json!({"id": "REQ", "kind": "complete_requires",
           "rationale": "Every dependency uses a declared grant.",
           "provenance": ["docs/architecture.md"], "decided_by": "architect"})
}

#[test]
fn warnings_cannot_retire_obligation_or_signature_holds() {
    let mut core = core_requiring_eval(true);
    let baseline = hold_rows(&usable(core.clone(), eval_with_signature()));
    assert_eq!(baseline.len(), 2);
    core["rules"] = json!([requires_rule(), signature_rule()]);
    assert!(hold_rows(&usable(core.clone(), eval_with_signature())).is_empty());
    core["rules"][0]["effect"] = json!("warn");
    core["rules"][1]["effect"] = json!("warn");
    assert_eq!(hold_rows(&usable(core, eval_with_signature())), baseline);
}

#[test]
fn active_rules_retire_only_enforced_member_constant_and_obligation_holds() {
    let mut core = core_requiring_eval(true);
    core["requires"][0]["uses"] = json!([{"type": "Order", "members": ["total"]}]);
    core["rules"] = json!([signature_rule(), requires_rule()]);

    let mut eval = node("eval");
    eval["provides"] = json!([{"id": "verdicts", "operations": [{"name": "decide", "binding": "archkeel_eval:decide",
        "signature": {"parameters": [], "returns": "bool"}}]}]);
    eval["types"] = json!([
        {
            "kind": "record",
            "name": "Order",
            "binding": "archkeel_eval:Order",
            "fields": [{"name": "total", "type": "integer"}],
            "methods": [{
                "name": "summary",
                "binding": "archkeel_eval.Order:summary",
                "signature": {"parameters": [], "returns": "text"}
            }]
        },
        {
            "kind": "enumeration",
            "name": "State",
            "binding": "archkeel_eval:State",
            "values": ["Open", {"name": "Closed", "fields": [{"name": "code", "type": "integer"}]}]
        }
    ]);
    eval["constants"] = json!([{
        "name": "LIMIT",
        "binding": "archkeel_eval:LIMIT",
        "type": "integer"
    }]);

    let enforced = usable(core.clone(), eval.clone());
    assert!(
        hold_rows(&enforced).is_empty(),
        "{:?}",
        hold_rows(&enforced)
    );

    // Keeping opaque DataType.kind and Operation.errors held honestly:
    let mut still_held_eval = eval;
    still_held_eval["provides"][0]["operations"][0]["errors"] = json!(["text"]);
    still_held_eval["types"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "kind": "opaque",
            "name": "Receipt",
            "binding": "archkeel_eval:Receipt"
        }));
    let held = usable(core, still_held_eval);
    assert_eq!(
        hold_rows(&held),
        [
            "hygiene:S8 member conformity:.archkeel.json",
            "hygiene:S8 signature conformity:.archkeel.json"
        ]
    );
}

#[test]
fn omittable_fields_and_untyped_methods_keep_s8_member_conformity_held() {
    let mut core = core_requiring_eval(true);
    core["rules"] = json!([signature_rule(), requires_rule()]);

    let mut omittable_eval = eval_with_signature();
    omittable_eval["types"] = json!([{
        "kind": "record",
        "name": "Order",
        "binding": "archkeel_eval:Order",
        "fields": [{"name": "note", "type": "text", "omittable": true}]
    }]);
    assert_eq!(
        hold_rows(&usable(core.clone(), omittable_eval)),
        ["hygiene:S8 member conformity:.archkeel.json"]
    );

    let mut untyped_method_eval = eval_with_signature();
    untyped_method_eval["types"] = json!([{
        "kind": "record",
        "name": "Order",
        "binding": "archkeel_eval:Order",
        "fields": [{"name": "total", "type": "integer"}],
        "methods": [{"name": "summary", "binding": "archkeel_eval.Order:summary"}]
    }]);
    assert_eq!(
        hold_rows(&usable(core, untyped_method_eval)),
        ["hygiene:S8 member conformity:.archkeel.json"]
    );
}

#[test]
fn one_signed_method_cannot_cover_an_unsigned_sibling() {
    let mut core = node("core");
    core["rules"] = json!([signature_rule()]);
    let mut provider = node("eval");
    provider["types"] = json!([{
        "kind": "record", "name": "Page", "binding": "app:Page",
        "fields": [{"name": "total", "type": "integer"}],
        "methods": [
            {"name": "count", "binding":"app.Page:count", "signature":{"parameters":[],"returns":"integer"}},
            {"name": "read", "binding":"app.Page:read"}
        ]
    }]);
    let mixed = usable(core.clone(), provider.clone());
    assert_eq!(
        hold_rows(&mixed),
        ["hygiene:S8 member conformity:.archkeel.json"]
    );
    provider["types"][0]["methods"][1]["signature"] = json!({"parameters":[],"returns":"text"});
    assert!(hold_rows(&usable(core, provider)).is_empty());
}
