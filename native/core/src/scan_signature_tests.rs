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
    plant_with(name, code, signature, (rule, "app.lib.impl:decide"), false)
}

fn plant_at(name: &str, code: &str, signature: &Value, (rule, binding): (bool, &str)) -> Value {
    plant_with(name, code, signature, (rule, binding), false)
}

fn plant_with(
    name: &str,
    code: &str,
    signature: &Value,
    (rule, binding): (bool, &str),
    with_order_type: bool,
) -> Value {
    let root = fixture_repository(name, "e2e-v6-python");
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
    if with_order_type {
        lib["types"] = json!([{"kind": "opaque", "name": "Order"}]);
    }
    lib["provides"] = json!([{"id": "api", "operations": [{"name": "decide", "binding": binding, "signature": signature}]}]);
    put(&root, "src/app/lib/.archkeel.json", &lib);
    let mut cli = node("cli");
    cli["requires"] = json!([{"component": "lib", "rationale": "Decide through the library.", "through": ["api.decide"]}]);
    put(&root, "src/app/cli/.archkeel.json", &cli);
    fs::write(root.join("src/app/lib/impl.py"), code).unwrap();
    // The fixture keeps a controllable violation in `main.py`; this plant uses the published operation only.
    fs::write(
        root.join("src/app/cli/main.py"),
        "from app.lib.impl import decide\n\n\ndef run(amount: int) -> bool:\n    return decide(amount)\n",
    )
    .unwrap();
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
    let frame = plant_with(
        "sig-named",
        code,
        &signature,
        (true, "app.lib.impl:decide"),
        true,
    );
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
    let rows = frame["details"]["SIG"].as_array().expect("detail rows");
    assert_eq!(rows.len(), 1, "{rows:?}");
    let row = &rows[0];
    let target = row["target"].as_str().unwrap_or("");
    assert!(
        target.contains("parameter amount") && target.contains("integer") && target.contains("str"),
        "{row}"
    );
    let evidence_id = row["evidence"][0].as_str().expect("evidence id");
    let place = &frame["locations"][evidence_id];
    assert_eq!(place["path"], "src/app/lib/impl.py", "{place}");
    assert!(
        place["line"].as_u64().is_some_and(|line| line >= 1),
        "{place}"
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
    assert!(
        hold.contains("annotation missing") && hold.contains("signature.unmeasured"),
        "{hold}"
    );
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

const METHOD: &str =
    "class Service:\n    def decide(self, amount: int) -> bool:\n        return amount > 0\n";

fn method_signature() -> Value {
    json!({"parameters": [{"name": "amount", "type": "integer"}], "returns": "bool"})
}

/// The receiver is measured (an instance method of the collector): the comparison leaves it out.
#[test]
fn a_method_with_a_measured_receiver_is_compared_without_the_receiver() {
    let at = "app.lib.impl.Service:decide";
    let frame = plant_at("sig-method", METHOD, &method_signature(), (true, at));
    assert_eq!(verdict(&frame, "SIG"), "PASS", "{}", summary(&frame));
    let changed = METHOD.replace("amount: int", "amount: str");
    let frame = plant_at(
        "sig-method-differ",
        &changed,
        &method_signature(),
        (true, at),
    );
    assert_eq!(verdict(&frame, "SIG"), "FAIL", "{}", summary(&frame));
}

/// A method that a decorator may replace has no measured method kind: the collector states no definition for it, so
/// the signature is UNKNOWN although the first parameter is called `self`. No name is read as a receiver.
#[test]
fn the_same_method_without_measured_evidence_is_unknown() {
    let code = format!(
        "def wrap(function):\n    return function\n\n\n{}",
        METHOD.replace("    def decide", "    @wrap\n    def decide")
    );
    let frame = plant_at(
        "sig-method-unmeasured",
        &code,
        &method_signature(),
        (true, "app.lib.impl.Service:decide"),
    );
    assert_eq!(verdict(&frame, "SIG"), "UNKNOWN", "{}", summary(&frame));
    assert!(
        frame["rule_holds"]["SIG"]
            .to_string()
            .contains("no observed definition"),
        "{}",
        frame["rule_holds"]
    );
}

/// A function whose first parameter is called `self` has no receiver: the parameter is compared.
#[test]
fn a_function_with_a_parameter_called_self_is_compared_as_declared() {
    let code = "def decide(self: int, amount: int) -> bool:\n    return True\n";
    let signature =
        json!({"parameters": [{"name": "amount", "type": "integer"}], "returns": "bool"});
    let frame = plant("sig-self-function", code, &signature, true);
    assert_eq!(verdict(&frame, "SIG"), "FAIL", "{}", summary(&frame));
    assert!(frame["details"]["SIG"].to_string().contains("parameters"));
}

/// An instance method whose receiver is not named `self` still uses the measured receiver evidence.
#[test]
fn a_method_with_a_non_self_receiver_parameter_is_compared_without_the_receiver() {
    let at = "app.lib.impl.Service:decide";
    let code = METHOD.replace("(self, amount: int)", "(ctx, amount: int)");
    let frame = plant_at("sig-method-ctx", &code, &method_signature(), (true, at));
    assert_eq!(verdict(&frame, "SIG"), "PASS", "{}", summary(&frame));
    let changed = code.replace("amount: int", "amount: str");
    let frame = plant_at(
        "sig-method-ctx-differ",
        &changed,
        &method_signature(),
        (true, at),
    );
    assert_eq!(verdict(&frame, "SIG"), "FAIL", "{}", summary(&frame));
}

/// `@staticmethod` has `Receiver::None`; `@classmethod` uses `Receiver::Parameter` regardless of its name.
#[test]
fn staticmethod_has_no_receiver_and_classmethod_uses_measured_receiver() {
    let at = "app.lib.impl.Service:decide";
    let static_ok = "class Service:\n    @staticmethod\n    def decide(amount: int) -> bool:\n        return amount > 0\n";
    let frame = plant_at("sig-static-ok", static_ok, &method_signature(), (true, at));
    assert_eq!(verdict(&frame, "SIG"), "PASS", "{}", summary(&frame));

    let static_extra = "class Service:\n    @staticmethod\n    def decide(ctx, amount: int) -> bool:\n        return amount > 0\n";
    let frame = plant_at(
        "sig-static-fail",
        static_extra,
        &method_signature(),
        (true, at),
    );
    assert_eq!(verdict(&frame, "SIG"), "FAIL", "{}", summary(&frame));
    assert!(frame["details"]["SIG"].to_string().contains("parameters"));

    let class_ok = "class Service:\n    @classmethod\n    def decide(klass, amount: int) -> bool:\n        return amount > 0\n";
    let frame = plant_at("sig-class-ok", class_ok, &method_signature(), (true, at));
    assert_eq!(verdict(&frame, "SIG"), "PASS", "{}", summary(&frame));
}

/// An instance method with no positional receiver parameter has `Receiver::NotMeasured` and is UNKNOWN.
#[test]
fn an_instance_method_without_positional_receiver_reports_receiver_not_measured() {
    let at = "app.lib.impl.Service:decide";
    let code =
        "class Service:\n    def decide(*, amount: int) -> bool:\n        return amount > 0\n";
    let frame = plant_at("sig-no-pos-receiver", code, &method_signature(), (true, at));
    assert_eq!(verdict(&frame, "SIG"), "UNKNOWN", "{}", summary(&frame));
    let hold = frame["rule_holds"]["SIG"].to_string();
    assert!(
        hold.contains("receiver not measured") && hold.contains("signature.unmeasured"),
        "{hold}"
    );
}

fn python_repo(name: &str, rules: Value, lib: Value, cli_code: &str) -> super::tests::Scratch {
    let root = fixture_repository(name, "e2e-v6-python");
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nlanguage = \"python\"\nroots = [\"src\"]\nnamespace = \"app\"\n",
    )
    .unwrap();
    let mut shop = node("app");
    shop["rules"] = rules;
    put(&root, ".archkeel.json", &shop);
    put(&root, "src/app/lib/.archkeel.json", &lib);
    let mut cli = node("cli");
    cli["requires"] =
        json!([{"component": "lib", "rationale": "Call decide.", "through": ["api.decide"]}]);
    put(&root, "src/app/cli/.archkeel.json", &cli);
    fs::write(root.join("src/app/cli/main.py"), cli_code).unwrap();
    root
}

/// CE3 (Python): an `opaque` type on a provider with a consumer grant MUST hold `S8 member conformity`
/// (UNKNOWN, never PASS), even when the consumer accesses members without `grant.uses`.
#[test]
fn ce3_python_opaque_type_with_consumer_grant_returns_unknown_never_pass() {
    let rules = json!([{"id": "REQUIRES", "kind": "complete_requires",
        "rationale": "Use only what is granted.", "provenance": ["docs/architecture.md"], "decided_by": "architect"}]);
    let mut lib = node("lib");
    lib["types"] =
        json!([{"kind": "opaque", "name": "Receipt", "binding": "app.lib.impl:Receipt"}]);
    lib["provides"] = json!([{"id": "api", "operations": [{"name": "decide", "binding": "app.lib.impl:decide"}]}]);
    let root = python_repo(
        "ce3-opaque",
        rules,
        lib,
        "from app.lib.impl import decide\n\n\ndef run() -> str:\n    r = decide()\n    return r.secret_token + r.audit_dump()\n",
    );
    fs::write(
        root.join("src/app/lib/impl.py"),
        "class Receipt:\n    secret_token: str = 's'\n    def audit_dump(self) -> str:\n        return self.secret_token\n\n\ndef decide() -> Receipt:\n    return Receipt()\n",
    )
    .unwrap();
    let res = frame(&request(&root)).0;
    assert_eq!(res["status"], "UNKNOWN", "{}", summary(&res));
    assert!(
        res["unsupported"]["rules"]
            .get("hygiene:S8 member conformity:.archkeel.json")
            .is_some(),
        "{}",
        summary(&res)
    );
}

/// CE4B (Python): an undeclared `__all__` export FAILS `BOUNDARY` while a declared re-export in
/// `__all__` passes, `__all__` does NOT break `SIG`, and `SIG` findings carry owning component,
/// `observed_binding`, and `contract_declaration`.
#[test]
fn ce4_python_undeclared_direct_public_def_and_all_reexports_preserve_sigs() {
    let rules = json!([
        {"id": "REQUIRES", "kind": "complete_requires", "rationale": "Use only what is granted.",
         "provenance": ["docs/architecture.md"], "decided_by": "architect"},
        {"id": "BOUNDARY", "kind": "interface_boundary", "rationale": "Only declared public API.",
         "provenance": ["docs/architecture.md"], "decided_by": "architect"},
        {"id": "SIG", "kind": "signature_conformity", "rationale": "Signatures match.",
         "provenance": ["docs/architecture.md"], "decided_by": "architect"}
    ]);
    let mut lib = node("lib");
    lib["provides"] = json!([{"id": "api", "operations": [{"name": "decide", "binding": "app.lib.impl:decide", "signature": declared()}]}]);
    let root = python_repo(
        "ce4-py-boundary-sigs",
        rules,
        lib,
        "from app.lib.impl import decide\n\n\ndef run(amount: int) -> bool:\n    return decide(amount)\n",
    );
    fs::write(
        root.join("src/app/lib/__init__.py"),
        "from app.lib.impl import decide, secret_refund\n__all__ = ['decide', 'secret_refund']\n",
    )
    .unwrap();
    fs::write(
        root.join("src/app/lib/impl.py"),
        format!("{VALID}\n\ndef secret_refund() -> int:\n    return 42\n"),
    )
    .unwrap();
    fs::write(
        root.join("src/app/lib/internal.py"),
        "def internal_helper() -> int:\n    return 1\n",
    )
    .unwrap();
    let res = frame(&request(&root)).0;
    assert_eq!(verdict(&res, "SIG"), "PASS", "{}", summary(&res));
    assert_eq!(verdict(&res, "BOUNDARY"), "FAIL", "{}", summary(&res));
    let findings = res["verification"]["findings"].as_array().unwrap();
    assert!(
        findings.iter().any(|f| f["rule"] == "BOUNDARY"
            && f["observed_binding"] == "app.lib:secret_refund"
            && f["contract_declaration"] == "component:lib#provides"
            && f["source_component"] == "lib"),
        "{findings:?}"
    );
    assert!(
        !findings
            .iter()
            .any(|f| f["observed_binding"] == "app.lib:decide"
                || f["observed_binding"] == "app.lib.internal:internal_helper"),
        "{findings:?}"
    );
    // SIG mismatch keeps owning component, `observed_binding`, and `contract_declaration`;
    // re-exporting only the declared `decide` in `__all__` keeps `BOUNDARY` PASS.
    fs::write(
        root.join("src/app/lib/impl.py"),
        "def decide(amount: str, note: str | None = None) -> bool:\n    return True\n",
    )
    .unwrap();
    fs::write(
        root.join("src/app/lib/__init__.py"),
        "from app.lib.impl import decide\n__all__ = ['decide']\n",
    )
    .unwrap();
    let bad = frame(&request(&root)).0;
    assert_eq!(verdict(&bad, "BOUNDARY"), "PASS", "{}", summary(&bad));
    assert_eq!(verdict(&bad, "SIG"), "FAIL", "{}", summary(&bad));
    let sig: Vec<&Value> = bad["verification"]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["rule"] == "SIG")
        .collect();
    assert_eq!(sig.len(), 1, "{sig:?}");
    assert_eq!(sig[0]["source_component"], "lib");
    assert_eq!(sig[0]["target_component"], "lib");
    assert_eq!(sig[0]["observed_binding"], "app.lib.impl:decide");
    assert_eq!(
        sig[0]["contract_declaration"],
        "component:lib#provides.api.decide"
    );
}
