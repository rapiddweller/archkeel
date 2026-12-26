// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `signature_conformity` and Rust `interface_boundary` through the real Core (Python + Rust).
//! Plants copy existing fixtures (`e2e-python`, `P-rust-story`); the fixtures are not changed.

use std::fs;

use serde_json::{json, Value};

use super::tests::{fixture_repository, frame, request};

fn summary(f: &Value) -> String {
    format!(
        "status {} reason {} rules {} violations {} holds {} unsupported {}",
        f["status"], f["reason"], f["rules"], f["violations"], f["rule_holds"], f["unsupported"]
    )
}

fn node(id: &str) -> Value {
    json!({"schema": "archkeel-contract-6", "id": id, "responsibilities": ["Own its directory."]})
}

fn rule(id: &str, kind: &str, prov: &str) -> Value {
    json!({"id": id, "kind": kind, "rationale": "Enforce.", "provenance": [prov], "decided_by": "architect"})
}

fn put(root: &std::path::Path, path: &str, value: &Value) {
    fs::write(root.join(path), value.to_string()).unwrap();
}

fn verdict<'a>(f: &'a Value, id: &str) -> &'a Value {
    &f["rules"][id][1]
}

fn check_rule(f: &Value, id: &str, expected: &str) {
    assert_eq!(verdict(f, id), expected, "{id}: {}", summary(f));
}

fn findings_of<'a>(f: &'a Value, id: &str) -> Vec<&'a Value> {
    f["verification"]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["rule"] == id)
        .collect()
}

const VALID: &str =
    "def decide(amount: int, note: str | None = None) -> bool:\n    return amount > 0\n";
const METHOD: &str =
    "class Service:\n    def decide(self, amount: int) -> bool:\n        return amount > 0\n";

fn declared() -> Value {
    json!({"parameters": [{"name": "amount", "type": "integer"}, {"name": "note", "type": {"optional": "text"}, "omittable": true}], "returns": "bool"})
}

fn method_sig() -> Value {
    json!({"parameters": [{"name": "amount", "type": "integer"}], "returns": "bool"})
}

fn plant(name: &str, code: &str, sig: &Value, with_rule: bool) -> Value {
    plant_with(name, code, sig, (with_rule, "app.lib.impl:decide"), false)
}

fn plant_at(name: &str, code: &str, sig: &Value, cfg: (bool, &str)) -> Value {
    plant_with(name, code, sig, cfg, false)
}

fn plant_with(
    name: &str,
    code: &str,
    sig: &Value,
    (with_rule, binding): (bool, &str),
    with_order: bool,
) -> Value {
    let mut rules = vec![rule(
        "REQUIRES",
        "complete_requires",
        "docs/architecture.md",
    )];
    if with_rule {
        rules.push(rule("SIG", "signature_conformity", "docs/architecture.md"));
    }
    let mut lib = node("lib");
    if with_order {
        lib["types"] = json!([{"kind": "opaque", "name": "Order"}]);
    }
    lib["provides"] = json!([{"id": "api", "operations": [{"name": "decide", "binding": binding, "signature": sig}]}]);
    let root = python_repo(
        name,
        json!(rules),
        lib,
        "from app.lib.impl import decide\n\n\ndef run(amount: int) -> bool:\n    return decide(amount)\n",
    );
    fs::write(root.join("src/app/lib/impl.py"), code).unwrap();
    frame(&request(&root)).0
}

/// The core looks for Pyrefly beside its executable. Cargo puts a test executable deeper.
#[cfg(unix)]
fn stage_pyrefly() {
    static STAGED: std::sync::Once = std::sync::Once::new();
    STAGED.call_once(|| {
        let exe = std::env::current_exe().unwrap();
        let mut above = exe.ancestors().skip(1).map(|dir| dir.join("pyrefly"));
        let link = above.next().unwrap();
        if !link.is_file() {
            let source = above
                .find(|path| path.is_file())
                .expect("make python-resolver-debug");
            std::os::unix::fs::symlink(source, link).unwrap();
        }
    });
}

fn python_repo(name: &str, rules: Value, lib: Value, cli_code: &str) -> super::tests::Scratch {
    #[cfg(unix)]
    stage_pyrefly();
    let root = fixture_repository(name, "e2e-python");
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
        json!([{"component": "lib", "rationale": "Decide.", "through": ["api.decide"]}]);
    put(&root, "src/app/cli/.archkeel.json", &cli);
    fs::write(root.join("src/app/cli/main.py"), cli_code).unwrap();
    root
}

fn rust_plant(
    name: &str,
    rules: Value,
    provides: Option<Value>,
    types: Option<Value>,
    lib_rs: &str,
) -> Value {
    let root = fixture_repository(name, "P-rust-story");
    let _ = fs::remove_file(root.join("src/stock.rs"));
    let _ = fs::remove_file(root.join("src/reservation.rs"));
    let mut contract = node("inventory");
    contract["rules"] = rules;
    if let Some(p) = provides {
        contract["provides"] = p;
    }
    if let Some(t) = types {
        contract["types"] = t;
    }
    put(&root, ".archkeel.json", &contract);
    fs::write(root.join("src/lib.rs"), lib_rs).unwrap();
    frame(&request(&root)).0
}

#[test]
fn constants_without_a_rule() {
    for (tag, code, expected) in [
        ("literal", "LIMIT = 3", "PASS"),
        ("typed", "LIMIT: int = 3", "PASS"),
        ("str", "LIMIT = 'three'", "FAIL"),
        ("bool", "LIMIT = True", "FAIL"),
        ("float", "LIMIT = 3.0", "FAIL"),
        ("any", "from typing import Any\nLIMIT: Any = 3", "UNKNOWN"),
        ("opaque", "LIMIT = int('3')", "UNKNOWN"),
        ("unbound", "LIMIT = 3", "UNKNOWN"),
    ] {
        let mut lib = node("lib");
        let mut constant = json!({"name":"LIMIT", "type":"integer"});
        if tag != "unbound" {
            constant["binding"] = json!("app.lib.impl:LIMIT");
        }
        lib["constants"] = json!([constant]);
        let root = python_repo(&format!("constant-{tag}"), json!([]), lib, "");
        put(&root, "src/app/cli/.archkeel.json", &node("cli"));
        fs::write(root.join("src/app/lib/impl.py"), code).unwrap();
        let f = frame(&request(&root)).0;
        check_rule(&f, "S8-CONFORMITY", expected);
        assert_eq!(f["status"], expected, "{}", summary(&f));
        if expected == "FAIL" {
            let detail = f["details"]["S8-CONFORMITY"].to_string();
            let row = findings_of(&f, "S8-CONFORMITY")[0];
            assert_eq!(row["contract_declaration"], "component:lib#constants.LIMIT");
            let expected = format!("declared integer, measured {tag}");
            assert!(detail.contains(&expected), "{detail}");
        }
    }
}

#[test]
fn python_pass_fail_and_hold_cases() {
    let ok = plant("sig-valid", VALID, &declared(), true);
    check_rule(&ok, "SIG", "PASS");
    assert_eq!(
        (&ok["status"], &ok["unsupported"]["rules"]),
        (&json!("PASS"), &json!({}))
    );
    let norule = plant("sig-norule", VALID, &declared(), false);
    assert_eq!(
        (&norule["status"], verdict(&norule, "REQUIRES")),
        (&json!("PASS"), &json!("PASS"))
    );

    let named_sig = json!({"parameters": [{"name": "amount", "type": "Order"}], "returns": "bool"});
    let named = plant_with(
        "sig-named",
        "class Order:\n    pass\n\n\ndef decide(amount: Order) -> bool:\n    return True\n",
        &named_sig,
        (true, "app.lib.impl:decide"),
        true,
    );
    check_rule(&named, "SIG", "UNKNOWN");
    assert!(named["rule_holds"]["SIG"]
        .to_string()
        .contains("annotation form not mapped"));

    let diff = plant(
        "sig-differ",
        &VALID.replace("amount: int", "amount: str"),
        &declared(),
        true,
    );
    check_rule(&diff, "SIG", "FAIL");
    let row = &diff["details"]["SIG"][0];
    let target = row["target"].as_str().unwrap_or("");
    assert!(
        target.contains("parameter amount") && target.contains("integer") && target.contains("str")
    );
    let loc = &diff["locations"][row["evidence"][0].as_str().unwrap()];
    assert_eq!(loc["path"], "src/app/lib/impl.py");
    assert!(loc["line"].as_u64().is_some_and(|l| l >= 1));

    for (tag, code, place) in [
        ("return", VALID.replace("-> bool", "-> str"), "return"),
        ("default", VALID.replace(" = None", ""), "parameter note"),
        ("name", VALID.replace("amount:", "total:"), "parameters"),
        ("async", VALID.replace("def ", "async def "), "async"),
    ] {
        let f = plant(&format!("sig-{tag}"), &code, &declared(), true);
        check_rule(&f, "SIG", "FAIL");
        assert!(f["details"]["SIG"].to_string().contains(place));
    }

    let unmap = plant(
        "sig-unmapped",
        &VALID.replace("amount: int", "amount: Any"),
        &declared(),
        true,
    );
    check_rule(&unmap, "SIG", "UNKNOWN");
    check_rule(&unmap, "REQUIRES", "PASS");
    let hold = unmap["rule_holds"]["SIG"].to_string();
    assert!(
        hold.contains("annotation form not mapped")
            && hold.contains("Python signature text not compared")
    );
    let miss_ann = plant(
        "sig-missing",
        &VALID.replace("amount: int", "amount"),
        &declared(),
        true,
    );
    let mhold = miss_ann["rule_holds"]["SIG"].to_string();
    assert!(mhold.contains("annotation missing") && mhold.contains("signature.unmeasured"));
    let both = plant(
        "sig-both",
        &VALID
            .replace("amount: int", "amount: str")
            .replace("note: str | None", "note: Any"),
        &declared(),
        true,
    );
    check_rule(&both, "SIG", "FAIL");
}

/// F3: a binding missing from a cleanly scanned module FAILS `SIG`; an unscanned module stays UNKNOWN.
#[test]
fn a_binding_missing_in_clean_module_fails_and_unscanned_stays_unknown() {
    let fail = plant(
        "sig-nobinding-fail",
        "def other() -> None:\n    return None\n",
        &declared(),
        true,
    );
    check_rule(&fail, "SIG", "FAIL");
    let sig = findings_of(&fail, "SIG");
    assert_eq!(sig.len(), 1, "{sig:?}");
    assert_eq!(sig[0]["observed_binding"], "app.lib.impl:decide");
    assert_eq!(
        sig[0]["contract_declaration"],
        "component:lib#provides.api.decide"
    );
    assert!(fail["details"]["SIG"]
        .to_string()
        .contains("definition: declared defined, measured missing"));

    let unscanned = plant_at(
        "sig-nobinding-unscanned",
        "def other() -> None:\n    return None\n",
        &declared(),
        (true, "app.lib.unscanned:decide"),
    );
    check_rule(&unscanned, "SIG", "UNKNOWN");
    assert!(unscanned["rule_holds"]["SIG"]
        .to_string()
        .contains("no observed definition"));
}

#[path = "scan_lifecycle_tests.rs"]
mod lifecycle;
#[path = "scan_method_tests.rs"]
mod methods;

#[test]
fn ce3_opaque_type_and_ce4_python_boundary_preserve_sigs() {
    let mut lib_ce3 = node("lib");
    lib_ce3["types"] =
        json!([{"kind": "opaque", "name": "Receipt", "binding": "app.lib.impl:Receipt"}]);
    lib_ce3["provides"] = json!([{"id": "api", "operations": [{"name": "decide", "binding": "app.lib.impl:decide"}]}]);
    let root3 = python_repo("ce3-opaque", json!([rule("REQUIRES", "complete_requires", "docs/architecture.md")]), lib_ce3,
        "from app.lib.impl import decide\n\n\ndef run() -> str:\n    r = decide()\n    return r.secret_token + r.audit_dump()\n");
    fs::write(root3.join("src/app/lib/impl.py"), "class Receipt:\n    secret_token: str = 's'\n    def audit_dump(self) -> str:\n        return self.secret_token\n\n\ndef decide() -> Receipt:\n    return Receipt()\n").unwrap();
    let res3 = frame(&request(&root3)).0;
    assert_eq!(res3["status"], "FAIL", "{}", summary(&res3));
    check_rule(&res3, "REQUIRES", "FAIL");
    assert!(
        res3["violations"]["REQUIRES"].as_u64().unwrap_or(0) >= 1,
        "{}",
        summary(&res3)
    );
    assert!(res3["unsupported"]["rules"]
        .get("hygiene:S8 member conformity:.archkeel.json")
        .is_some());
    fs::write(
        root3.join("src/app/cli/main.py"),
        "from app.lib.impl import decide\n\n\ndef run() -> bool:\n    return decide() is not None\n",
    )
    .unwrap();
    let res3_clean = frame(&request(&root3)).0;
    assert_eq!(res3_clean["status"], "UNKNOWN", "{}", summary(&res3_clean));
    check_rule(&res3_clean, "REQUIRES", "PASS");
    assert!(res3_clean["unsupported"]["rules"]
        .get("hygiene:S8 member conformity:.archkeel.json")
        .is_some());

    let rules4 = json!([
        rule("REQUIRES", "complete_requires", "docs/architecture.md"),
        rule("BOUNDARY", "interface_boundary", "docs/architecture.md"),
        rule("SIG", "signature_conformity", "docs/architecture.md"),
    ]);
    let mut lib4 = node("lib");
    lib4["provides"] = json!([{"id": "api", "operations": [{"name": "decide", "binding": "app.lib.impl:decide", "signature": declared()}]}]);
    let root4 = python_repo("ce4-py-boundary-sigs", rules4, lib4,
        "from app.lib.impl import decide\n\n\ndef run(amount: int) -> bool:\n    return decide(amount)\n");
    fs::write(
        root4.join("src/app/lib/__init__.py"),
        "from app.lib.impl import decide, secret_refund\n__all__ = ['decide', 'secret_refund']\n",
    )
    .unwrap();
    fs::write(
        root4.join("src/app/lib/impl.py"),
        format!("{VALID}\n\ndef secret_refund() -> int:\n    return 42\n"),
    )
    .unwrap();
    fs::write(
        root4.join("src/app/lib/internal.py"),
        "def internal_helper() -> int:\n    return 1\n",
    )
    .unwrap();
    let res4 = frame(&request(&root4)).0;
    check_rule(&res4, "SIG", "PASS");
    check_rule(&res4, "BOUNDARY", "FAIL");
    assert!(findings_of(&res4, "BOUNDARY")
        .iter()
        .any(|f| f["observed_binding"] == "app.lib:secret_refund"
            && f["contract_declaration"] == "component:lib#provides"
            && f["source_component"] == "lib"));
    fs::write(
        root4.join("src/app/lib/impl.py"),
        "def decide(amount: str, note: str | None = None) -> bool:\n    return True\n",
    )
    .unwrap();
    fs::write(
        root4.join("src/app/lib/__init__.py"),
        "from app.lib.impl import decide\n__all__ = ['decide']\n",
    )
    .unwrap();
    let bad4 = frame(&request(&root4)).0;
    check_rule(&bad4, "BOUNDARY", "PASS");
    check_rule(&bad4, "SIG", "FAIL");
    let sig = findings_of(&bad4, "SIG");
    assert_eq!(
        (
            sig.len(),
            &sig[0]["observed_binding"],
            &sig[0]["contract_declaration"]
        ),
        (
            1,
            &json!("app.lib.impl:decide"),
            &json!("component:lib#provides.api.decide")
        )
    );
}

/// F1 + F2 + F3 (Rust): deterministic Rust signature conformity PASS, FAIL, and UNKNOWN end-to-end.
#[test]
fn rust_signature_conformity_covers_pass_fail_and_unknown_end_to_end() {
    let rules = json!([rule(
        "SIG",
        "signature_conformity",
        "docs/architecture/inventory.md"
    )]);
    let types = json!([
        {"kind": "opaque", "name": "Order"},
        {"kind": "opaque", "name": "ChargeErr"},
        {"kind": "opaque", "name": "Service"}
    ]);
    let provides = json!([{"id": "api", "operations": [
        {"name": "charge", "binding": "inventory.inventory:charge", "signature": {
            "parameters": [{"name": "amount", "type": "integer"}, {"name": "note", "type": {"optional": "text"}},
                {"name": "raw", "type": "bytes"}, {"name": "tags", "type": {"list": "text"}}],
            "returns": {"result": ["Order", "ChargeErr"]}
        }},
        {"name": "ping", "binding": "inventory.inventory:ping", "signature": {"parameters": [{"name": "msg", "type": "text"}], "returns": "unit"}},
        {"name": "run", "binding": "inventory.inventory:run", "async": true, "signature": {
            "parameters": [{"name": "counts", "type": {"map": ["text", "integer"]}}],
            "returns": {"tuple": ["bool", "integer"]}
        }},
        {"name": "decide", "binding": "inventory.inventory.Service:decide", "signature": {"parameters": [{"name": "amount", "type": "integer"}], "returns": "bool"}},
        {"name": "make", "binding": "inventory.inventory.Service:make", "signature": {"parameters": [{"name": "id", "type": "integer"}], "returns": "Service"}}
    ]}]);
    let ok_src = "use std::collections::HashMap;\nmacro_rules! noop { () => {}; }\npub struct Order { pub id: u64 }\npub struct ChargeErr;\npub struct Service { id: u64 }\npub fn charge(amount: i64, note: Option<&str>, raw: &[u8], tags: &[String]) -> Result<Order, ChargeErr> { let _ = (amount, note, raw, tags); Ok(Order { id: 1 }) }\npub fn ping(msg: &str) { let _ = msg; }\npub async fn run(counts: HashMap<String, usize>) -> (bool, i32) { (counts.is_empty(), 0) }\nimpl Service { pub fn decide(&self, amount: i64) -> bool { self.id > 0 && amount > 0 } pub fn make(id: u64) -> Service { Service { id } } }\n";
    // #3152: the last name does not prove `Order`, `ChargeErr` and `Service`.
    let named = ["charge", "make"];
    let mut builtin = provides.clone();
    builtin[0]["operations"]
        .as_array_mut()
        .unwrap()
        .retain(|operation| !named.iter().any(|name| operation["name"] == *name));
    let ok = rust_plant(
        "rs-sig-pass",
        rules.clone(),
        Some(builtin),
        Some(types.clone()),
        ok_src,
    );
    check_rule(&ok, "SIG", "PASS");
    let open = rust_plant(
        "rs-sig-named",
        rules.clone(),
        Some(provides),
        Some(types.clone()),
        ok_src,
    );
    check_rule(&open, "SIG", "UNKNOWN");
    let holds = open["rule_holds"]["SIG"].to_string();
    for name in named {
        assert!(holds.contains(name), "{name} missing in {holds}");
        assert!(holds.contains("type identity not proven"), "{holds}");
    }

    let bad_provides = json!([{"id": "api", "operations": [
        {"name": "ping", "binding": "inventory.inventory:ping", "signature": {"parameters": [{"name": "msg", "type": "text"}], "returns": "bool"}},
        {"name": "order", "binding": "inventory.inventory:order", "signature": {"parameters": [], "returns": "Order"}},
        {"name": "sync_fn", "binding": "inventory.inventory:sync_fn", "async": true, "signature": {"parameters": [], "returns": "unit"}},
        {"name": "gone", "binding": "inventory.inventory:gone", "signature": {"parameters": [], "returns": "bool"}}
    ]}]);
    let fail = rust_plant("rs-sig-fail", rules.clone(), Some(bad_provides), Some(types.clone()),
        "pub fn ping(msg: &str) { let _ = msg; }\npub fn order() -> String { String::new() }\npub fn sync_fn() {}\n");
    check_rule(&fail, "SIG", "FAIL");
    let details = fail["details"]["SIG"].to_string();
    for want in [
        "return: declared bool, measured ()",
        "return: declared Order, measured String",
        "async: declared true, measured false",
        "definition: declared defined, measured missing",
    ] {
        assert!(details.contains(want), "{want} missing in {details}");
    }
    assert!(findings_of(&fail, "SIG")
        .iter()
        .any(|f| f["observed_binding"] == "inventory.inventory:gone"
            && f["contract_declaration"] == "component:inventory#provides.api.gone"));

    let unk_provides = json!([{"id": "api", "operations": [
        {"name": "show", "binding": "inventory.inventory:show", "signature": {"parameters": [{"name": "x", "type": "text"}], "returns": "bool"}},
        {"name": "dyn_op", "binding": "inventory.inventory:dyn_op", "signature": {"parameters": [{"name": "x", "type": "Order"}], "returns": "bool"}},
        {"name": "maybe", "binding": "inventory.inventory:maybe", "signature": {"parameters": [], "returns": "bool"}}
    ]}]);
    let unk = rust_plant("rs-sig-unk", rules, Some(unk_provides), Some(types),
        "unknown_macro!();\npub fn show(x: impl std::fmt::Display) -> bool { let _ = x; true }\npub fn dyn_op(x: &dyn std::fmt::Debug) -> bool { let _ = x; true }\n");
    check_rule(&unk, "SIG", "UNKNOWN");
    assert!(unk["rule_holds"]["SIG"]
        .to_string()
        .contains("Rust signature text not compared"));
}

/// F9 (Rust BOUNDARY): inline private `mod` (`internal_inline`, `sealed`) PASS, while top-level
/// undeclared `pub fn` FAILS even on a component with an empty public interface.
#[test]
fn rust_boundary_inline_private_mod_passes_and_undeclared_top_level_or_empty_interface_fails() {
    let rules = json!([rule(
        "BOUNDARY",
        "interface_boundary",
        "docs/architecture/inventory.md"
    )]);
    let provides =
        json!([{"id": "api", "operations": [{"name": "op", "binding": "inventory.inventory:op"}]}]);
    let clean = rust_plant("rs-bnd-inline-ok", rules.clone(), Some(provides.clone()), None,
        "mod internal_inline { pub fn helper_inline() {} }\nmod sealed { pub trait Sealed {} }\npub fn op() {}\n");
    check_rule(&clean, "BOUNDARY", "PASS");

    let leak = rust_plant("rs-bnd-top-fail", rules.clone(), Some(provides), None,
        "mod internal_inline { pub fn helper_inline() {} }\npub fn op() {}\npub fn secret_op() {}\n");
    check_rule(&leak, "BOUNDARY", "FAIL");
    assert!(leak["details"]["BOUNDARY"]
        .to_string()
        .contains("secret_op"));

    let empty = rust_plant(
        "rs-bnd-empty-fail",
        rules,
        None,
        None,
        "pub fn leaked_op() {}\n",
    );
    check_rule(&empty, "BOUNDARY", "FAIL");
    assert!(empty["details"]["BOUNDARY"]
        .to_string()
        .contains("leaked_op"));
}
