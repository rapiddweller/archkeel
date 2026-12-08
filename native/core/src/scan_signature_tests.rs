// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `signature_conformity` through the real Core, for Python: the declared signature of an operation is compared
//! with the signature text that the collector measured. A joined run of several parts has no symbol table, so these
//! plants are one part (the E2E fixture `e2e-v6-python`, copied: the fixture itself is not changed).

use std::fs;

use serde_json::{json, Value};

use super::tests::{fixture_repository, frame, request};

fn summary(frame: &Value) -> String {
    format!(
        "status {} rules {} violations {} holds {} unsupported {}",
        frame["status"],
        frame["rules"],
        frame["violations"],
        frame["rule_holds"],
        frame["unsupported"]
    )
}

fn node(id: &str) -> Value {
    json!({"schema": "archkeel-contract-6", "id": id, "responsibilities": ["Own its directory."]})
}

fn put(root: &std::path::Path, path: &str, value: &Value) {
    fs::write(root.join(path), value.to_string()).unwrap();
}

/// `lib` declares `api.decide` bound to `app.lib.impl:decide`; `cli` may call it. `code` is `impl.py`.
fn plant(name: &str, code: &str, signature: &Value, rule: bool) -> Value {
    let root = fixture_repository(name, "e2e-v6-python");
    fs::remove_file(root.join("src/app/cli/shortcut.py")).unwrap();
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nlanguage = \"python\"\nroots = [\"src\"]\nnamespace = \"app\"\n",
    )
    .unwrap();
    let mut shop = node("app");
    let mut rules = vec![
        json!({"id": "REQUIRES", "kind": "complete_requires", "rationale": "Use only what is granted.",
        "provenance": ["docs/architecture.md"], "decided_by": "architect"}),
    ];
    if rule {
        rules.push(json!({"id": "SIG", "kind": "signature_conformity",
            "rationale": "A declared signature agrees with the measured one.",
            "provenance": ["docs/architecture.md"], "decided_by": "architect"}));
    }
    shop["rules"] = json!(rules);
    put(&root, ".archkeel.json", &shop);
    let mut lib = node("lib");
    lib["types"] = json!([{"kind": "opaque", "name": "Order"}]);
    lib["provides"] = json!([{"id": "api", "operations": [{"name": "decide", "binding": "app.lib.impl:decide", "signature": signature}]}]);
    put(&root, "src/app/lib/.archkeel.json", &lib);
    let mut cli = node("cli");
    cli["requires"] = json!([{"component": "lib", "rationale": "Decide through the library.", "through": ["api.decide"]}]);
    put(&root, "src/app/cli/.archkeel.json", &cli);
    fs::write(root.join("src/app/lib/impl.py"), code).unwrap();
    frame(&request(&root)).0
}

fn declared() -> Value {
    json!({"parameters": [{"name": "amount", "type": "integer"}, {"name": "note", "type": {"optional": "text"}, "omittable": true}],
        "returns": "bool"})
}

/// A named declared type has no mapping in this slice: the operation is held, never matched by name.
#[test]
fn a_declared_named_type_is_unknown_even_when_the_annotation_has_its_name() {
    let signature = json!({"parameters": [{"name": "amount", "type": "Order"}], "returns": "bool"});
    let code = "class Order:\n    pass\n\n\ndef decide(amount: Order) -> bool:\n    return True\n";
    let frame = plant("sig-named", code, &signature, true);
    assert_eq!(verdict(&frame, "SIG"), "UNKNOWN", "{}", summary(&frame));
    assert!(frame["rule_holds"]["SIG"]
        .to_string()
        .contains("annotation form not mapped"));
}

const VALID: &str =
    "def decide(amount: int, note: str | None = None) -> bool:\n    return amount > 0\n";

fn verdict<'a>(frame: &'a Value, rule: &str) -> &'a Value {
    &frame["rules"][rule][1]
}

#[test]
fn a_valid_typed_operation_passes_and_holds_nothing() {
    let frame = plant("sig-valid", VALID, &declared(), true);
    assert_eq!(verdict(&frame, "SIG"), "PASS", "{}", summary(&frame));
    assert_eq!(frame["status"], "PASS", "{}", summary(&frame));
    assert_eq!(
        frame["unsupported"]["rules"],
        json!({}),
        "{}",
        summary(&frame)
    );
}

/// Without the rule nothing compares the signature, so the declared signature is still held (never a PASS).
#[test]
fn without_the_rule_a_typed_operation_stays_held() {
    let frame = plant("sig-norule", VALID, &declared(), false);
    assert_eq!(frame["status"], "UNKNOWN", "{}", summary(&frame));
    assert_eq!(verdict(&frame, "REQUIRES"), "PASS");
}

#[test]
fn a_changed_parameter_type_fails_with_its_place() {
    let frame = plant(
        "sig-differ",
        &VALID.replace("amount: int", "amount: str"),
        &declared(),
        true,
    );
    assert_eq!(verdict(&frame, "SIG"), "FAIL", "{}", summary(&frame));
    assert_eq!(frame["status"], "FAIL");
    let text = frame["details"]["SIG"].to_string();
    assert!(
        text.contains("parameter amount") && text.contains("integer") && text.contains("str"),
        "{text}"
    );
}

#[test]
fn a_changed_return_a_default_and_a_parameter_name_each_fail() {
    for (name, code, place) in [
        ("return", VALID.replace("-> bool", "-> str"), "return"),
        ("default", VALID.replace(" = None", ""), "parameter note"),
        ("name", VALID.replace("amount:", "total:"), "parameters"),
        ("async", VALID.replace("def ", "async def "), "async"),
    ] {
        let frame = plant(&format!("sig-{name}"), &code, &declared(), true);
        assert_eq!(
            verdict(&frame, "SIG"),
            "FAIL",
            "{name}: {}",
            summary(&frame)
        );
        assert!(
            frame["details"]["SIG"].to_string().contains(place),
            "{name}: {}",
            frame["details"]
        );
    }
}

#[test]
fn an_unmapped_annotation_form_is_unknown_and_names_the_form() {
    let frame = plant(
        "sig-unmapped",
        &VALID.replace("amount: int", "amount: Any"),
        &declared(),
        true,
    );
    assert_eq!(verdict(&frame, "SIG"), "UNKNOWN", "{}", summary(&frame));
    let hold = frame["rule_holds"]["SIG"].to_string();
    assert!(
        hold.contains("annotation form not mapped")
            && hold.contains("Python signature text not compared"),
        "{hold}"
    );
    assert_eq!(frame["status"], "UNKNOWN");
    assert_eq!(
        verdict(&frame, "REQUIRES"),
        "PASS",
        "the other rules still decide"
    );
}

#[test]
fn a_missing_annotation_is_unknown_and_names_it() {
    let frame = plant(
        "sig-missing",
        &VALID.replace("amount: int", "amount"),
        &declared(),
        true,
    );
    let hold = frame["rule_holds"]["SIG"].to_string();
    assert!(hold.contains("annotation missing"), "{hold}");
    assert_eq!(frame["status"], "UNKNOWN");
}

#[test]
fn a_proven_difference_is_never_overridden_by_an_unknown() {
    let code = VALID
        .replace("amount: int", "amount: str")
        .replace("note: str | None", "note: Any");
    let frame = plant("sig-both", &code, &declared(), true);
    assert_eq!(verdict(&frame, "SIG"), "FAIL", "{}", summary(&frame));
    assert_eq!(frame["status"], "FAIL");
}

#[test]
fn a_binding_that_the_code_does_not_define_is_unknown() {
    let frame = plant(
        "sig-nobinding",
        "def other() -> None:\n    return None\n",
        &declared(),
        true,
    );
    let hold = frame["rule_holds"]["SIG"].to_string();
    assert!(hold.contains("no observed definition"), "{hold}");
}
