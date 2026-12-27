// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Compare declared methods against Python source in the native scan.

use std::path::Path;

use super::super::tests::Scratch;
use super::*;

#[test]
fn signatures_without_a_rule() {
    for (tag, code, want, reason) in [
        (
            "overload",
            format!("from typing import overload\n@overload\ndef decide(amount: int) -> bool: ...\n@overload\ndef decide(amount: int, note: str) -> bool: ...\n{VALID}"),
            "UNKNOWN",
            "did not read the whole signature",
        ),
        (
            "return",
            VALID.replace("-> bool", "-> str"),
            "FAIL",
            "return: declared bool, measured str",
        ),
        (
            "async",
            VALID.replace("def ", "async def "),
            "FAIL",
            "async: declared false, measured true",
        ),
        (
            "default",
            VALID.replace(" = None", ""),
            "FAIL",
            "declared optional, measured required",
        ),
        (
            "name",
            VALID.replace("note:", "other:"),
            "FAIL",
            "parameters",
        ),
        (
            "any",
            format!(
                "from typing import Any\n{}",
                VALID.replace("amount: int", "amount: Any")
            ),
            "UNKNOWN",
            "Any",
        ),
        (
            "keyword",
            VALID.replace("note:", "*, note:"),
            "UNKNOWN",
            "keyword_only",
        ),
        (
            "positional",
            VALID.replace("note:", "/, note:"),
            "UNKNOWN",
            "positional_only",
        ),
    ] {
        let f = plant(&format!("default-{tag}"), &code, &declared(), false);
        check_rule(&f, "S8-CONFORMITY", want);
        let evidence = if want == "FAIL" {
            &f["details"]
        } else {
            &f["rule_holds"]
        };
        assert!(
            evidence["S8-CONFORMITY"].to_string().contains(reason),
            "{evidence}"
        );
    }
}

#[test]
fn members_without_a_rule() {
    let record = json!({"kind":"record","name":"Row","binding":"app.lib.impl:Row",
        "fields":[{"name":"size","type":"integer"}],"methods":[{"name":"read"}]});
    let valid = "class Row:\n    size: int\n    def read(self): pass\n";
    let mut unbound = record.clone();
    unbound.as_object_mut().unwrap().remove("binding");
    let state = json!({"kind":"enumeration","name":"State","binding":"app.lib.impl:State","values":["Open"]});
    let enumeration = "from enum import Enum\nclass State(Enum):\n    Open = 1\n";
    for (tag, spec, code, want, reason) in [
        ("match", record.clone(), valid.to_owned(), "PASS", ""),
        (
            "safe",
            record.clone(),
            valid.replace("read(self)", "read(self, n: int = 1) -> int"),
            "PASS",
            "",
        ),
        (
            "slots",
            record.clone(),
            valid.replace("size: int", "__slots__: tuple = ('size',)"),
            "FAIL",
            "field __slots__",
        ),
        (
            "type",
            record.clone(),
            valid.replace("int", "str"),
            "FAIL",
            "declared integer, measured str",
        ),
        (
            "field",
            record.clone(),
            valid.replace("size", "count"),
            "FAIL",
            "field size",
        ),
        (
            "method",
            record.clone(),
            valid.replace("read", "write"),
            "FAIL",
            "method read",
        ),
        (
            "any",
            record.clone(),
            format!("from typing import Any\n{}", valid.replace("int", "Any")),
            "UNKNOWN",
            "",
        ),
        (
            "partial",
            record.clone(),
            valid.replace("size: int", "size = int('1')"),
            "UNKNOWN",
            "",
        ),
        ("decorated", record.clone(), format!("class Published:\n    size: int\n    def read(self): pass\ndef replace(cls): return Published\n@replace\n{}", valid.replace("int", "str")), "UNKNOWN", ""),
        ("unbound", unbound, valid.to_owned(), "UNKNOWN", ""),
        ("enum", state.clone(), enumeration.to_owned(), "PASS", ""),
        (
            "variant",
            state,
            enumeration.replace("Open", "Closed"),
            "FAIL",
            "variant Open",
        ),
    ] {
        let mut lib = node("lib");
        lib["types"] = json!([spec]);
        let root = python_repo(&format!("members-{tag}"), json!([]), lib, "");
        put(&root, "src/app/cli/.archkeel.json", &node("cli"));
        fs::write(root.join("src/app/lib/impl.py"), code).unwrap();
        let f = frame(&request(&root)).0;
        check_rule(&f, "S8-CONFORMITY", want);
        assert_eq!(f["status"], want, "{tag}: {}", summary(&f));
        if tag == "match" || tag == "enum" {
            let config = root.join("archkeel.toml");
            let scan = fs::read_to_string(&config).unwrap();
            fs::write(config, scan + "python = \"3.11\"\n").unwrap();
            check_rule(&frame(&request(&root)).0, "S8-CONFORMITY", "PASS");
        }
        if want == "FAIL" {
            let detail = f["details"]["S8-CONFORMITY"].to_string();
            assert!(detail.contains(reason), "{detail}");
            if tag == "slots" {
                assert!(!detail.contains("field size"), "{detail}");
                assert!(f["rule_holds"]["S8-CONFORMITY"]
                    .to_string()
                    .contains("partial"));
            }
        }
    }
}

fn member_repo(tag: &str, lib: Value, version: &str) -> super::super::tests::Scratch {
    let root = python_repo(tag, json!([]), lib, "");
    put(&root, "src/app/cli/.archkeel.json", &node("cli"));
    let config = root.join("archkeel.toml");
    let scan = fs::read_to_string(&config).unwrap();
    fs::write(config, format!("{scan}python = \"{version}\"\n")).unwrap();
    root
}

#[test]
fn field_expressions_can_bind_unlisted_class_members() {
    let mut lib = node("lib");
    lib["types"] = json!([{"kind":"record","name":"Row","binding":"app.lib.impl:Row",
        "fields":[{"name":"label","type":"integer"},{"name":"size","type":"integer"}]}]);
    let root = member_repo("field-effects", lib, "3.12");
    for (imports, field, expected) in [
        ("", "label: ((size := 1) and int) = 1", "UNKNOWN"),
        ("", "label: int = (size := 1)", "UNKNOWN"),
        ("", "label: (lambda: int)() = 1", "UNKNOWN"),
        (
            "from __future__ import annotations\n",
            "label: (lambda: int)() = 1",
            "FAIL",
        ),
        (
            "from __future__ import annotations\n",
            "label: int = (size := 1)",
            "UNKNOWN",
        ),
    ] {
        fs::write(
            root.join("src/app/lib/impl.py"),
            format!("{imports}class Row:\n    {field}\n"),
        )
        .unwrap();
        let f = frame(&request(&root)).0;
        check_rule(&f, "S8-CONFORMITY", expected);
        if expected == "FAIL" {
            assert!(f["details"]["S8-CONFORMITY"]
                .to_string()
                .contains("field size: declared integer, measured missing"));
        } else {
            assert!(f["rule_holds"]["S8-CONFORMITY"]
                .to_string()
                .contains("partial"));
        }
    }
}

#[test]
fn method_headers_can_bind_unlisted_class_members() {
    for (tag, header, declares_size) in [
        ("extra", "read(self, default=(size := 1))", false),
        ("default", "read(self, default=(size := 1))", true),
        ("annotation", "read(self, arg: (size := int))", true),
        ("return", "read(self) -> factory()", false),
        ("lambda", "read(self, *, f=lambda x=(size := 1): x)", true),
    ] {
        let mut fields = vec![json!({"name":"label","type":"integer"})];
        if declares_size {
            fields.push(json!({"name":"size","type":"integer"}));
        }
        let mut lib = node("lib");
        lib["types"] = json!([{"kind":"record","name":"Row","binding":"app.lib.impl:Row",
            "fields":fields,"methods":[{"name":"read"}]}]);
        let root = member_repo(&format!("header-{tag}"), lib, "3.11");
        fs::write(
            root.join("src/app/lib/impl.py"),
            format!("class Row:\n    label: int\n    def {header}: pass\n"),
        )
        .unwrap();
        let f = frame(&request(&root)).0;
        check_rule(&f, "S8-CONFORMITY", "UNKNOWN");
        assert!(
            f["rule_holds"]["S8-CONFORMITY"]
                .to_string()
                .contains("partial"),
            "{tag}: {}",
            summary(&f)
        );
    }
}

#[test]
fn python_receivers_methods_static_class_and_decorators() {
    let at = "app.lib.impl.Service:decide";
    let wrapped = format!(
        "def wrap(f):\n    return f\n\n\n{}",
        METHOD.replace("    def decide", "    @wrap\n    def decide")
    );
    let replaced = format!("def replace(cls): return type('Empty', (), {{}})\n@replace\n{METHOD}");
    let ctx_code = METHOD.replace("(self, amount: int)", "(ctx, amount: int)");
    let cases = [
        ("sig-method", METHOD.to_owned(), "PASS", None),
        ("sig-replaced", replaced, "UNKNOWN", Some("binding can change")),
        ("sig-method-differ", METHOD.replace("amount: int", "amount: str"), "FAIL", None),
        ("sig-method-unmeasured", wrapped, "UNKNOWN", Some("no observed definition")),
        ("sig-ctx", ctx_code.clone(), "PASS", None),
        ("sig-ctx-bad", ctx_code.replace("amount: int", "amount: str"), "FAIL", None),
        ("sig-st-ok", "class Service:\n    @staticmethod\n    def decide(amount: int) -> bool:\n        return amount > 0\n".to_owned(), "PASS", None),
        ("sig-st-bad", "class Service:\n    @staticmethod\n    def decide(ctx, amount: int) -> bool:\n        return amount > 0\n".to_owned(), "FAIL", None),
        ("sig-cm-ok", "class Service:\n    @classmethod\n    def decide(klass, amount: int) -> bool:\n        return amount > 0\n".to_owned(), "PASS", None),
        ("sig-kw", "class Service:\n    def decide(*, amount: int) -> bool:\n        return amount > 0\n".to_owned(), "UNKNOWN", Some("receiver not measured")),
    ];
    for (name, code, expected, hold_sub) in cases {
        let f = plant_at(name, &code, &method_sig(), (true, at));
        check_rule(&f, "SIG", expected);
        if let Some(sub) = hold_sub {
            assert!(
                f["rule_holds"]["SIG"].to_string().contains(sub),
                "{name}: {}",
                f["rule_holds"]
            );
        }
    }
    let fn_self = plant(
        "sig-self-fn",
        "def decide(self: int, amount: int) -> bool:\n    return True\n",
        &method_sig(),
        true,
    );
    check_rule(&fn_self, "SIG", "FAIL");
    assert!(fn_self["details"]["SIG"].to_string().contains("parameters"));
}

#[test]
fn python_planned_type_and_active_method_and_constant_have_separate_evidence() {
    let mut lib = node("lib");
    lib["provides"] = json!([{"id":"api","operations":[{"name":"decide","binding":"app.lib.impl:decide","signature":declared()}]}]);
    lib["types"] = json!([
        {"kind":"opaque","name":"Row","lifecycle":"planned"},
        {"kind":"opaque","name":"Page","binding":"app.lib.impl:Page","methods":[
            {"name":"read","binding":"app.lib.impl.Page:read","signature":{"parameters":[],"returns":"bool"}}
        ]}
    ]);
    lib["constants"] = json!([{"name":"LIMIT","binding":"app.lib.impl:LIMIT","type":"integer"}]);
    let rules = json!([rule("SIG", "signature_conformity", "docs/architecture.md")]);
    let root = python_repo("active-member", rules, lib.clone(), "");
    let scan = |code: &str| {
        fs::write(root.join("src/app/lib/impl.py"), format!("{VALID}\n{code}")).unwrap();
        frame(&request(&root)).0
    };
    let valid = "LIMIT: int = 1\nclass Page:\n    def read(self) -> bool:\n        return True\n";
    let mut constants = lib.clone();
    constants["types"].as_array_mut().unwrap().pop();
    put(&root, "src/app/lib/.archkeel.json", &constants);
    let ok = scan(valid);
    check_rule(&ok, "SIG", "PASS");
    assert!(ok["unsupported"]["rules"]
        .get("hygiene:S6 lifecycle:.archkeel.json")
        .is_some());
    put(&root, "src/app/lib/.archkeel.json", &lib);
    check_rule(&scan(valid), "SIG", "PASS");
    let partial = scan(&valid.replace("class Page:", "class Page(object):"));
    check_rule(&partial, "SIG", "UNKNOWN");
    assert!(partial["rule_holds"]["SIG"]
        .to_string()
        .contains("member inventory is partial"));
    let missing = scan(
        &valid
            .replace("class Page:", "class Page(object):")
            .replace("read(self)", "other(self)"),
    );
    check_rule(&missing, "SIG", "UNKNOWN");
    assert!(missing["rule_holds"]["SIG"]
        .to_string()
        .contains("no observed definition"));
    for (code, reason) in [
        (
            valid.replace("LIMIT: int = 1", "LIMIT: str = '1'"),
            "type: declared integer, measured str",
        ),
        (
            valid.replace("bool:\n        return True", "int:\n        return 1"),
            "return: declared bool, measured int",
        ),
    ] {
        let failed = scan(&code);
        check_rule(&failed, "SIG", "FAIL");
        assert!(
            failed["details"]["SIG"].to_string().contains(reason),
            "{}",
            failed["details"]["SIG"]
        );
    }
    lib["types"][1]["methods"][0]
        .as_object_mut()
        .unwrap()
        .remove("binding");
    put(&root, "src/app/lib/.archkeel.json", &lib);
    let unknown = scan(valid);
    check_rule(&unknown, "SIG", "UNKNOWN");
    assert!(unknown["rule_holds"]["SIG"]
        .to_string()
        .contains("binding missing"));
}

#[test]
fn a_planned_operation_or_grant_cannot_cover_a_real_import() {
    let rules = json!([rule("REQ", "complete_requires", "docs/architecture.md")]);
    for (name, planned_op, planned_grant, want) in [
        ("built", false, false, "PASS"),
        ("planned-op", true, false, "FAIL"),
        ("planned-grant", false, true, "FAIL"),
    ] {
        let mut lib = node("lib");
        lib["provides"] =
            json!([{"id":"api","operations":[{"name":"decide","binding":"app.lib.impl:decide"}]}]);
        if planned_op {
            lib["provides"][0]["operations"][0]["lifecycle"] = json!("planned");
        }
        let root = python_repo(
            name,
            rules.clone(),
            lib,
            "from app.lib.impl import decide\n",
        );
        fs::write(root.join("src/app/lib/impl.py"), VALID).unwrap();
        if planned_grant {
            let mut cli = node("cli");
            cli["requires"] = json!([{"component":"lib","rationale":"Plan access.","through":["api.decide"],"lifecycle":"planned"}]);
            put(&root, "src/app/cli/.archkeel.json", &cli);
        }
        let result = frame(&request(&root)).0;
        check_rule(&result, "REQ", want);
        if planned_op || planned_grant {
            assert!(result["unsupported"]["rules"]
                .get("hygiene:S6 lifecycle:.archkeel.json")
                .is_none());
            assert!(!findings_of(&result, "REQ").is_empty());
        }
    }
}

#[test]
fn planned_operation_method_and_grant_do_not_hold_lifecycle() {
    let rules = json!([rule("REQ", "complete_requires", "docs/architecture.md")]);
    let mut lib = node("lib");
    lib["provides"] = json!([{"id":"api","operations":[
        {"name":"decide","binding":"app.lib.impl:decide","lifecycle":"planned"}]}]);
    lib["types"] = json!([{"kind":"opaque","name":"Page","binding":"app.lib.impl:Page","methods":[
        {"name":"read","binding":"app.lib.impl.Page:read","lifecycle":"planned"}]}]);
    let root = python_repo("planned-intent", rules, lib, "");
    let mut cli = node("cli");
    cli["requires"] = json!([{"component":"lib","rationale":"Plan access.","through":["api.decide"],"lifecycle":"planned"}]);
    put(&root, "src/app/cli/.archkeel.json", &cli);
    fs::write(
        root.join("src/app/lib/impl.py"),
        "class Page:\n    def read(self): pass\ndef decide(): pass\n",
    )
    .unwrap();
    let result = frame(&request(&root)).0;
    check_rule(&result, "REQ", "PASS");
    assert!(result["unsupported"]["rules"]
        .get("hygiene:S6 lifecycle:.archkeel.json")
        .is_none());
    assert!(!result["unsupported"]["rules"]
        .to_string()
        .contains("lifecycle.planned_built"));
}

#[test]
fn returning_a_type_does_not_activate_a_planned_method() {
    let rules = json!([rule("REQ", "complete_requires", "docs/architecture.md")]);
    let mut lib = node("lib");
    lib["provides"] = json!([{"id":"api","operations":[{"name":"decide","binding":"app.lib.impl:decide","signature":{"parameters":[],"returns":"Page"}}]}]);
    lib["types"] = json!([{"kind":"opaque","name":"Page","binding":"app.lib.impl:Page","methods":[
        {"name":"read","binding":"app.lib.impl.Page:read","lifecycle":"planned"},
        {"name":"now","binding":"app.lib.impl.Page:now"}
    ]}]);
    let root = python_repo("planned-method", rules, lib, "");
    fs::write(root.join("src/app/lib/impl.py"),"class Page:\n    def read(self): pass\n    def now(self): pass\ndef decide() -> Page: return Page()\n").unwrap();
    fs::write(
        root.join("src/app/cli/main.py"),
        "from app.lib.impl import decide\npage = decide()\npage.now()\n",
    )
    .unwrap();
    let transport = frame(&request(&root)).0;
    check_rule(&transport, "REQ", "FAIL");
    assert!(transport["details"]["REQ"].to_string().contains("Page.now"));

    let mut cli = node("cli");
    cli["requires"] = json!([{
        "component":"lib", "rationale":"Use the active method.", "through":["api.decide"],
        "uses":[{"type":"Page","members":["now"]}]
    }]);
    put(&root, "src/app/cli/.archkeel.json", &cli);
    for (body, expected) in [
        ("def run(p: Page): return p.now()", "PASS"),
        ("def run(p: Page): return p.read()", "FAIL"),
        ("page = decide()\npage.now()", "PASS"),
        ("page = decide()\npage.read()", "FAIL"),
        ("decide().read()", "FAIL"),
    ] {
        fs::write(
            root.join("src/app/cli/main.py"),
            format!("from app.lib.impl import Page, decide\n{body}\n"),
        )
        .unwrap();
        let f = frame(&request(&root)).0;
        check_rule(&f, "REQ", expected);
        if expected == "FAIL" {
            assert!(
                f["details"]["REQ"].to_string().contains("Page.read"),
                "{}",
                f["details"]
            );
        }
    }
}

#[path = "scan_owner_tests.rs"]
mod owner;

fn signed_method_fixture(name: &str) -> Scratch {
    let root = fixture_repository(name, "P-rust-story");
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nroots = [\"demo\"]\nnamespace = \"demo\"\nlanguage = \"python\"\n",
    )
    .unwrap();
    fs::create_dir(root.join("demo")).unwrap();
    fs::write(root.join("demo/__init__.py"), "").unwrap();
    root
}

fn bind_counter_method(root: &Path, binding: &str) {
    let mut contract = node("demo");
    contract["types"] = json!([{
        "name": "Counter", "kind": "opaque", "binding": "demo.source:Counter",
        "methods": [{"name": "count", "binding": binding,
            "signature": {"parameters": [], "returns": "integer"}}]
    }]);
    put(root, ".archkeel.json", &contract);
}

const UNRELATED_COUNTER_METHODS: &str = "\
class Counter:
    def count(self) -> str:
        return \"one\"

class Other:
    def count(self) -> int:
        return 1
";

#[test]
fn signed_method_binding_must_name_the_declared_method() {
    let root = signed_method_fixture("signed-method-binding");
    let classes = UNRELATED_COUNTER_METHODS;
    let inherited = "\
class Base:
    def count(self) -> int:
        return 1

class Counter(Base):
    pass
";
    let function = format!("{classes}\ndef free() -> int:\n    return 1\n");
    for (binding, source, expected) in [
        ("demo.source.Other:count", classes, "FAIL"),
        ("demo.source:free", function.as_str(), "UNKNOWN"),
        ("demo.source.Base:count", inherited, "UNKNOWN"),
    ] {
        bind_counter_method(&root, binding);
        fs::write(root.join("demo/source.py"), source).unwrap();
        let f = frame(&request(&root)).0;
        check_rule(&f, "S8-CONFORMITY", expected);
        if expected == "FAIL" {
            assert_method_owner_finding(&f);
        } else {
            assert!(findings_of(&f, "S8-CONFORMITY").is_empty(), "{binding}");
        }
    }
}

#[test]
fn signed_method_owner_is_unproven_for_a_class_assignment() {
    let root = signed_method_fixture("signed-method-assignment");
    bind_counter_method(&root, "demo.source.Other:count");
    fs::write(
        root.join("demo/source.py"),
        "class Other:\n    def count(self) -> int: return 3\nclass Base: pass\nclass Counter(Base): count = Other.count\n",
    )
    .unwrap();
    let f = frame(&request(&root)).0;
    check_rule(&f, "S8-CONFORMITY", "UNKNOWN");
    assert!(findings_of(&f, "S8-CONFORMITY").is_empty());
}

#[test]
fn signed_method_rejects_an_unrelated_owner_when_the_class_defines_the_method() {
    let root = signed_method_fixture("signed-method-with-own-definition");
    bind_counter_method(&root, "demo.source.Other:count");
    let with_empty_base = format!(
        "class Base: pass\n{}",
        UNRELATED_COUNTER_METHODS.replace("class Counter:", "class Counter(Base):")
    );
    let with_base = with_empty_base.replace(
        "class Base: pass",
        "class Base:\n    def inherited(self) -> int: return 1",
    );
    let with_attribute = UNRELATED_COUNTER_METHODS.replace(
        "class Counter:\n",
        "class Counter:\n    def __init__(self):\n        self.n = 0\n\n",
    );
    let with_base_and_attribute = with_base.replace(
        "class Counter(Base):\n",
        "class Counter(Base):\n    def __init__(self):\n        self.n = 0\n\n",
    );
    let reported_source = with_base.replace(
        "class Counter(Base):\n",
        "class Counter(Base):\n    def other(self) -> int:\n        return 1\n\n",
    ) + "\ndef free() -> int:\n    return 1\n";
    for (case, source) in [
        ("no base or attribute", UNRELATED_COUNTER_METHODS),
        ("empty base", &with_empty_base),
        ("base with a method", &with_base),
        ("instance attribute", &with_attribute),
        ("base and instance attribute", &with_base_and_attribute),
        ("reported source", &reported_source),
    ] {
        fs::write(root.join("demo/source.py"), source).unwrap();
        let f = frame(&request(&root)).0;
        assert_eq!(
            verdict(&f, "S8-CONFORMITY"),
            "FAIL",
            "{case}: {}",
            summary(&f)
        );
        let [finding]: [&Value; 1] = findings_of(&f, "S8-CONFORMITY").try_into().unwrap();
        assert!(
            finding["cause"].as_str().unwrap().contains("method owner"),
            "{case}: {finding}"
        );
    }
}

#[test]
fn signed_method_owner_is_unproven_for_a_decorated_class() {
    let root = signed_method_fixture("signed-method-decorated-owner");
    bind_counter_method(&root, "demo.source.Other:count");
    fs::write(
        root.join("archkeel.toml"),
        "[scan]\nroots = [\".\"]\nnamespace = \"\"\nlanguage = \"python\"\n",
    )
    .unwrap();
    fs::create_dir(root.join("tools")).unwrap();
    fs::write(
        root.join("tools/__init__.py"),
        "def replace(cls):\n    from demo.source import Other\n    class Derived(Other): pass\n    return Derived\n",
    )
    .unwrap();
    let before_counter = "\
from tools import replace

class Other:
    def count(self) -> int:
        return 1

class Base:
    pass

@replace
class Counter(Base):
";
    for body in [
        "    pass\n",
        "    def count(self) -> str:\n        return 'one'\n",
    ] {
        fs::write(
            root.join("demo/source.py"),
            format!("{before_counter}{body}"),
        )
        .unwrap();
        let f = frame(&request(&root)).0;
        assert_eq!(
            f["verification"]["coverage"][0]["states"]["source"],
            "complete"
        );
        check_rule(&f, "S8-CONFORMITY", "UNKNOWN");
        assert!(findings_of(&f, "S8-CONFORMITY").is_empty());
    }
}

#[test]
fn signed_method_cannot_disprove_unreported_typescript_heritage() {
    let root = fixture_repository("signed-method-typescript-heritage", "H-typescript");
    let module = "shop.src.owners_x2e_ts";
    let mut contract = node("shop");
    contract["types"] = json!([{
        "name": "Counter", "kind": "opaque", "binding": format!("{module}:Counter"),
        "methods": [{"name": "count", "binding": format!("{module}.Base:count"),
            "signature": {"parameters": [], "returns": "number"}}]
    }]);
    put(&root, ".archkeel.json", &contract);
    fs::write(
        root.join("src/owners.ts"),
        "export class Base { count(): number { return 1; } }\n\
         export class Counter extends Base { static count(): number { return 2; } }\n",
    )
    .unwrap();
    let f = frame(&request(&root)).0;
    check_rule(&f, "S8-CONFORMITY", "UNKNOWN");
    assert!(f["rule_holds"]["S8-CONFORMITY"]
        .to_string()
        .contains("their bases are not proven"));
    assert!(findings_of(&f, "S8-CONFORMITY").is_empty());
}

#[test]
fn signed_method_owner_is_unproven_with_incomplete_scan_coverage() {
    let root = signed_method_fixture("signed-method-partial-coverage");
    bind_counter_method(&root, "demo.source.Other:count");
    fs::write(root.join("demo/source.py"), UNRELATED_COUNTER_METHODS).unwrap();
    fs::write(root.join("demo/broken.py"), "# coding: latin-1\n").unwrap();
    let f = frame(&request(&root)).0;
    assert_eq!(
        f["verification"]["coverage"][0]["states"]["source"],
        "partial"
    );
    check_rule(&f, "S8-CONFORMITY", "UNKNOWN");
    assert!(findings_of(&f, "S8-CONFORMITY").is_empty());
}

fn assert_method_owner_finding(f: &Value) {
    let findings = findings_of(f, "S8-CONFORMITY");
    assert_eq!(findings.len(), 1, "{findings:?}");
    let detail = &f["details"]["S8-CONFORMITY"][0];
    let cause = detail["cause"].as_str().unwrap();
    assert!(cause.contains("binding"), "{cause}");
    assert!(!cause.contains("signature"), "{cause}");
    assert!(cause.contains("demo.source.Counter"), "{cause}");
    assert!(cause.contains("demo.source.Other"), "{cause}");
    let evidence = detail["evidence"].as_array().unwrap();
    for line in [2, 6] {
        assert!(evidence
            .iter()
            .any(|id| f["locations"][id.as_str().unwrap()]["line"] == line));
    }
}

#[test]
fn a_reexported_owner_keeps_its_signed_method() {
    let root = fixture_repository("signed-method-reexport", "P-rust-story");
    let mut contract = node("inventory");
    contract["types"] = json!([{
        "name": "Counter", "kind": "opaque", "binding": "inventory.inventory:Counter",
        "methods": [{"name": "count", "binding": "inventory.inventory.implementation.Counter:count",
            "signature": {"parameters": [], "returns": "bool"}}]
    }]);
    put(&root, ".archkeel.json", &contract);
    let lib = fs::read_to_string(root.join("src/lib.rs")).unwrap();
    fs::write(
        root.join("src/lib.rs"),
        format!("{lib}\nmod implementation;\npub use implementation::Counter;\n"),
    )
    .unwrap();
    fs::write(
        root.join("src/implementation.rs"),
        "pub struct Counter;\nimpl Counter { pub fn count(&self) -> bool { true } }\n",
    )
    .unwrap();
    check_rule(&frame(&request(&root)).0, "S8-CONFORMITY", "PASS");
}
