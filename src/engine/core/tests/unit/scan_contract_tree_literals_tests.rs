// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{fs, json, node, request, root};
use crate::scan::tests::{fixture_repository, frame};

#[test]
fn python_written_constant_reexport_checks_exact_permit() {
    for (name, imported, permit, expected) in [
        ("facade", "LIMIT", true, "PASS"),
        ("incomplete-alias", "LIMIT", true, "FAIL"),
        ("sibling", "OTHER", true, "FAIL"),
        ("ungranted", "LIMIT", false, "FAIL"),
        ("absent", "MISSING", true, "FAIL"),
        ("unresolved", "LIMIT", true, "UNKNOWN"),
        ("unresolved-alias", "PUBLIC", true, "UNKNOWN"),
        ("ungranted-constant", "PUBLIC", true, "FAIL"),
        ("unrelated", "LIMIT", true, "FAIL"),
    ] {
        let repo = fixture_repository(name, "S-python-open-contract");
        let mut root = root();
        root["requires"] = json!([]);
        let mut provider = node("provider");
        provider["constants"] = json!([
            {"name": "LIMIT", "binding": "shop.provider.values:LIMIT", "type": "integer"},
            {"name": "OTHER", "binding": "shop.provider.values:OTHER", "type": "integer"}
        ]);
        let mut consumer = node("consumer");
        if permit {
            consumer["requires"] = json!([{
                "component": "provider", "rationale": "Read only the declared limit.", "through": [], "constants": ["LIMIT"]
            }]);
        }
        let mut direct = node("direct");
        direct["requires"] = json!([{
            "component": "provider", "rationale": "Read the same canonical limit directly.", "through": [], "constants": ["LIMIT"]
        }]);
        let operation_only = name == "unrelated";
        if operation_only {
            provider.as_object_mut().unwrap().remove("constants");
        }
        let direct_symbol = if matches!(name, "unrelated" | "ungranted-constant") {
            provider["provides"] = json!([{"id": "operations", "operations": [
                {"name": "read", "binding": "shop.provider.values:read"}
            ]}]);
            let operation_grant = json!([{
                "component": "provider", "rationale": "Call the declared operation only.", "through": ["operations.read"]
            }]);
            consumer["requires"] = operation_grant.clone();
            if operation_only {
                direct["requires"] = operation_grant;
                "read"
            } else {
                "LIMIT"
            }
        } else {
            "LIMIT"
        };
        let facade = match name {
            "unresolved-alias" | "ungranted-constant" => "from shop.provider.values import LIMIT as PUBLIC, OTHER\n__all__ = list(('PUBLIC', 'OTHER'))\n",
            "unresolved" | "unrelated" => "from shop.provider.values import LIMIT, OTHER\n__all__ = list(('LIMIT', 'OTHER'))\n",
            _ => "from shop.provider.values import LIMIT, OTHER\n__all__ = ['LIMIT', 'OTHER']\n",
        };
        let limit = match name {
            "incomplete-alias" => "from typing import TypeAlias\nLIMIT: TypeAlias = Missing",
            _ => "LIMIT = 1",
        };
        for (path, content) in [
            (
                "archkeel.toml",
                "[scan]\nlanguage = 'python'\nroots = ['shop']\nnamespace = 'shop'\n".to_owned(),
            ),
            (".archkeel.json", root.to_string()),
            ("shop/__init__.py", String::new()),
            ("shop/provider/.archkeel.json", provider.to_string()),
            ("shop/provider/__init__.py", String::new()),
            (
                "shop/provider/values.py",
                format!("{limit}\nOTHER = 2\ndef read():\n    return LIMIT\n"),
            ),
            ("shop/provider/api.py", facade.to_owned()),
            ("shop/consumer/.archkeel.json", consumer.to_string()),
            ("shop/consumer/__init__.py", String::new()),
            ("shop/direct/.archkeel.json", direct.to_string()),
            (
                "shop/direct/use_value.py",
                format!("from shop.provider.values import {direct_symbol}\n"),
            ),
            (
                "shop/consumer/use_value.py",
                format!("from shop.provider.api import {imported}\n"),
            ),
        ] {
            let path = repo.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        let frame = frame(&request(&repo)).0;
        assert_eq!(frame["rules"]["ASSIGN"][1], "PASS", "{name}");
        assert_eq!(
            frame["rules"]["REQ"][1],
            expected,
            "{name}: {}",
            json!({"details": frame["details"], "holds": frame["rule_holds"], "verification": frame["verification"]["gap_breakdown"]})
        );
    }
}

#[test]
fn computed_constant_needs_proven_binding_and_exact_grant() {
    for (name, value, imported, permit, expected) in [
        (
            "enum-set",
            "frozenset({Mode.A, Mode.B})",
            "MODES",
            true,
            "PASS",
        ),
        ("sibling-set", "frozenset({Mode.A})", "OTHER", true, "FAIL"),
        (
            "missing-grant",
            "frozenset({Mode.A})",
            "MODES",
            false,
            "FAIL",
        ),
        (
            "unknown-source",
            "frozenset(available())",
            "MODES",
            true,
            "UNKNOWN",
        ),
        ("mutated", "frozenset({Mode.A})", "MODES", true, "UNKNOWN"),
        ("hash", "frozenset({Mode.A})", "MODES", true, "UNKNOWN"),
        ("escaped", "frozenset({Mode.A})", "MODES", true, "UNKNOWN"),
        ("shadowed", "frozenset({Mode.A})", "MODES", true, "UNKNOWN"),
    ] {
        let repo = fixture_repository(name, "S-python-open-contract");
        let mut root = root();
        root["requires"] = json!([]);
        let mut provider = node("provider");
        provider["types"] = json!([{"name":"ModeSet","kind":"opaque","lifecycle":"planned"}]);
        provider["constants"] = json!([
            {"name":"MODES","binding":"shop.provider.values:MODES","type":"ModeSet"},
            {"name":"OTHER","binding":"shop.provider.values:OTHER","type":"ModeSet"}
        ]);
        let mut consumer = node("consumer");
        if permit {
            consumer["requires"] = json!([{
                "component":"provider","rationale":"Read only the declared modes.","through":[],"constants":["MODES"]
            }]);
        }
        let intervening = match name {
            "shadowed" => "def frozenset(items): return items\n",
            "mutated" => "type.__setattr__(Mode, 'A', object())\n",
            "hash" => "Mode.__hash__ = None\n",
            "escaped" => "expose(Mode)\n",
            _ => "",
        };
        let source = format!("from enum import StrEnum\nclass Mode(StrEnum):\n    A = 'a'\n    B = 'b'\n{intervening}MODES: frozenset[Mode] = {value}\nOTHER = frozenset({{Mode.B}})\n");
        let frame = value_frame(&repo, root, provider, consumer, source, imported);
        assert_eq!(frame["rules"]["REQ"][1], expected, "{name}: {frame}");
    }
}

#[test]
fn explicit_alias_import_requires_one_origin_and_the_exact_grant() {
    for (name, expression, expected) in [
        ("union", "(X |\n Y)", "PASS"),
        ("nullable-union", "X | Y | None", "PASS"),
        ("tuple", "tuple[Path, ...]", "PASS"),
        ("callback", "Callable[..., str]", "PASS"),
        ("nested", "Callable[[Path, str], dict[str, str]]", "PASS"),
        ("unfinished", "...", "UNKNOWN"),
        ("tuple-key", "tuple[..., str]", "PASS"),
        ("callback-key", "Callable[str, ...]", "PASS"),
        ("shadowed-tuple", "tuple[str, ...]\ntuple = X", "UNKNOWN"),
        (
            "shadowed-callable",
            "Callable[..., str]\nCallable = X",
            "UNKNOWN",
        ),
        ("computed", "X | factory()", "UNKNOWN"),
        ("operator", "X & Y", "UNKNOWN"),
        ("rebound", "X | Y\nElement = X", "UNKNOWN"),
        ("ambiguous", "X | Y\nif flag: Element = X", "UNKNOWN"),
    ] {
        for facade in [false, true] {
            let definition =
                format!("from pathlib import Path\nclass X: pass\nclass Y: pass\nElement: TypeAlias = {expression}");
            let result = check_alias_import(
                name,
                &definition,
                "Element\nclass Box:\n    fn: Element",
                expected,
                facade,
            );
            let items = result["verification"]["access_conformance"]["items"]
                .as_array()
                .unwrap();
            let entry = items
                .iter()
                .find(|item| item["observed_binding"] == "shop.provider.values:Element")
                .unwrap();
            assert_eq!(entry["source_component"], "consumer");
            assert_eq!(entry["target_component"], "provider");
            assert!(!entry["evidence"].as_array().unwrap().is_empty());
            if matches!(name, "rebound" | "ambiguous") {
                assert_eq!(entry["verdict"], "undecided");
                assert_eq!(
                    entry["reason"],
                    "the import has no proven unique binding or origin"
                );
            }
            if expected != "PASS" {
                continue;
            }
            assert_eq!(entry["verdict"], "covered");
            check_alias_import(name, &definition, "Other", "FAIL", facade);
            let call = "Element\nElement.other()";
            check_alias_import(name, &definition, call, "FAIL", facade);
            if facade {
                check_alias_import(
                    name,
                    &definition,
                    "Element\nfrom shop.provider.origin import Element as Private",
                    "FAIL",
                    true,
                );
            }
        }
    }
    check_alias_import("missing", "", "Element", "UNKNOWN", true);
}

#[test]
fn incomplete_alias_operands_remain_undecided_at_both_ports() {
    for facade in [false, true] {
        for (name, source, cause) in [
            ("missing", "class X: pass\nElement: TypeAlias = X | Missing", "missing name"),
            ("missing-member", "class X: pass\nElement: TypeAlias = X | X.Missing", "missing nested member"),
            ("missing-argument", "from pathlib import Path\nElement: TypeAlias = Callable[[Path, Missing], str]", "missing name"),
            ("later-binding", "Element: TypeAlias = Later | str\nclass Later: pass", "late binding"),
            ("late-chain", "Earlier: TypeAlias = T\nT = int\nElement: TypeAlias = Earlier", "late binding"),
            ("first-inherited", "A: TypeAlias = T\nT = int\nElement: TypeAlias = tuple[A, Missing]", "late binding"),
            ("first-direct", "A: TypeAlias = T\nT = int\nElement: TypeAlias = tuple[Missing, A]", "missing name"),
            ("self-module", "from . import values as own\nElement: TypeAlias = own.Missing", "missing nested member"),
            ("opaque", "from typing import Any as Opaque\nElement: TypeAlias = tuple[Opaque, ...]", "opaque operand"),
            ("opaque-member", "import typing as t\nElement: TypeAlias = list[t.Any]", "opaque operand"),
            ("opaque-prefix", "import typing as t\nElement: TypeAlias = t.Any.Child", "opaque operand"),
            ("reexport-cycle", "from .cycle import Loop as Loop\nElement: TypeAlias = Loop", "missing name"),
            ("opaque-alias", "from typing import Any as Opaque\nEarlier: TypeAlias = tuple[Opaque, ...]\nElement: TypeAlias = Earlier", "opaque operand"),
            ("imported-opaque-alias", "from .models import Incomplete as Model\nElement: TypeAlias = Model | str", "opaque operand"),
            ("reexported-missing", "from . import models as models\nElement: TypeAlias = models.Missing | str", "missing nested member"),
            ("reexported-opaque", "from . import models as models\nElement: TypeAlias = models.Incomplete | str", "opaque operand"),
            ("nested-missing", "from . import models\nElement: TypeAlias = models.Outer.Missing | str", "missing nested member"),
            ("missing-head", "Element: TypeAlias = Missing[int]", "missing name"),
            ("missing-literal", "from typing import Literal\nElement: TypeAlias = Literal[Missing]", "missing name"),
            ("missing-metadata", "from typing import Annotated\nElement: TypeAlias = Annotated[str, Missing]", "missing name"),
            ("computed-chain", "X: TypeAlias = factory()\nElement: TypeAlias = X", "opaque operand"),
            ("ambiguous-operand", "X = int\nX = str\nElement: TypeAlias = X", "opaque operand"),
            ("opaque-call", "Element: TypeAlias = resolve()", "opaque operand"),
            ("forward", "Element: TypeAlias = 'Missing'", "opaque operand"),
            ("self-reference", "Element: TypeAlias = list[Element]", "late binding"),
        ] {
            let name = format!("alias-incomplete-{name}");
            let result = check_alias_import(&name, source, "Element", "UNKNOWN", facade);
            let entry = result["verification"]["access_conformance"]["items"]
                .as_array().unwrap().iter()
                .find(|item| item["observed_binding"] == "shop.provider.values:Element")
                .unwrap();
            assert_eq!(entry["verdict"], "undecided", "{name} facade={facade}");
            assert_eq!(entry["reason"], cause, "{name} facade={facade}");
            let holds = &result["rule_holds"]["REQ"];
            assert!(holds.as_array().unwrap().iter().any(|hold|
                hold["reason"].as_str().unwrap().contains(cause)), "{name}: {holds}");
            assert!(!entry["evidence"].as_array().unwrap().is_empty());
        }
    }
}

#[test]
fn valid_operands_keep_the_alias_at_both_ports() {
    for facade in [false, true] {
        for module in [".models", "shop.provider.models"] {
            let union = format!("from {module} import X\nElement: TypeAlias = X | str");
            check_alias_import("alias-valid-union", &union, "Element", "PASS", facade);
            let source = format!(
                "from {module} import Earlier as Model\nElement: TypeAlias = tuple[Model, ...]"
            );
            check_alias_import("alias-valid-model", &source, "Element", "PASS", facade);
        }
        for (name, source) in [
            ("dotted", "import collections.abc\nElement: TypeAlias = collections.abc.Iterable[str]"),
            ("nested-class-operand", "class Outer:\n    class Inner: pass\nElement: TypeAlias = Outer.Inner | str"),
            ("local-any", "class Any: pass\nElement: TypeAlias = tuple[Any, ...]"),
            ("local-missing", "class Missing: pass\nElement: TypeAlias = Missing | str"),
            ("prior-alias", "Earlier: TypeAlias = str\nElement: TypeAlias = tuple[Earlier, ...]"),
            ("builtin", "class Model: pass\nElement: TypeAlias = type[Model] | range | memoryview | ValueError"),
        ] {
            let name = format!("alias-valid-{name}");
            check_alias_import(&name, source, "Element", "PASS", facade);
            check_alias_import(&name, source, "Other", "FAIL", facade);
        }
    }
}

#[test]
fn alias_grants_cover_only_proven_local_bindings() {
    for (name, definition, imported, expected) in [
        (
            "type-alias",
            "Element: TypeAlias = etree._Element",
            "Element",
            "PASS",
        ),
        (
            "sibling-alias",
            "Element: TypeAlias = etree._Element",
            "Other",
            "FAIL",
        ),
        (
            "callable-alias",
            "from pathlib import Path\nElement: TypeAlias = Callable[[Path], bytes]",
            "Element",
            "PASS",
        ),
        ("implicit-alias", "Element = set[str]", "Element", "UNKNOWN"),
        (
            "alias-target",
            "class Concrete: pass\nElement: TypeAlias = Concrete",
            "Concrete",
            "FAIL",
        ),
        (
            "computed-alias",
            "Element: TypeAlias = resolve()",
            "Element",
            "UNKNOWN",
        ),
        (
            "computed-index",
            "Element: TypeAlias = resolve()[0]",
            "Element",
            "UNKNOWN",
        ),
        (
            "computed-prefix",
            "Element: TypeAlias = resolve().classref",
            "Element",
            "UNKNOWN",
        ),
        (
            "computed-argument",
            "Element: TypeAlias = Callable[[resolve()], bytes]",
            "Element",
            "UNKNOWN",
        ),
        ("unknown-alias", "Element = resolve()", "Element", "UNKNOWN"),
        (
            "replaced-alias",
            "Element: TypeAlias = etree._Element\nElement = resolve()",
            "Element",
            "UNKNOWN",
        ),
        ("wrong-kind", "class Element: pass", "Element", "FAIL"),
    ] {
        check_alias_import(name, definition, imported, expected, false);
    }
}

#[test]
fn alias_use_distinguishes_annotation_operation_and_escape() {
    for (name, imported, expected) in [
        ("alias-constructor", "Element\nElement()", "FAIL"),
        ("alias-member", "Element as Local\nLocal.other()", "FAIL"),
        ("alias-mixed", "Element\nvalue: Element\nElement()", "FAIL"),
        ("alias-annotation", "Element\nvalue: Element", "PASS"),
        (
            "alias-shadow",
            "Element\ndef run(Element): return Element()",
            "UNKNOWN",
        ),
        (
            "alias-decorator",
            "Element\n@Element\ndef run(): pass",
            "UNKNOWN",
        ),
        (
            "alias-base",
            "Element\nclass Child(Element): pass",
            "UNKNOWN",
        ),
        ("alias-escape", "Element\nctor = Element\nctor()", "UNKNOWN"),
        ("alias-list", "Element\nvalue: list[Element]", "PASS"),
        (
            "alias-argument",
            "Element\nvalue: factory(Element)",
            "UNKNOWN",
        ),
        ("alias-index", "Element\nElement[0]", "FAIL"),
    ] {
        check_alias_import(
            name,
            "Element: TypeAlias = etree._Element",
            imported,
            expected,
            false,
        );
    }
}

pub(super) fn check_alias_import(
    name: &str,
    definition: &str,
    imported: &str,
    expected: &str,
    facade: bool,
) -> serde_json::Value {
    let repo = fixture_repository(name, "S-python-open-contract");
    fs::create_dir_all(repo.join("shop/provider")).unwrap();
    fs::write(
        repo.join("shop/provider/cycle.py"),
        "from .cycle import Loop as Loop\n",
    )
    .unwrap();
    fs::write(
        repo.join("shop/provider/models.py"),
        "from typing import TypeAlias, Any as Opaque\nfrom pathlib import Path as Path\nimport pathlib as paths\nclass X: pass\nclass Outer:\n    class Inner: pass\nEarlier: TypeAlias = str\nIncomplete: TypeAlias = tuple[Opaque, ...]\n",
    )
    .unwrap();
    fs::write(
        repo.join("shop/provider/api.py"),
        "from . import models as models\nfrom .models import X as Public, Outer as Wrapper, Path as File, Opaque as Hidden, paths as paths\n",
    )
    .unwrap();
    let mut root = root();
    root["requires"] = json!([]);
    let mut provider = node("provider");
    provider["types"] = json!([
        {"kind":"alias","name":"Element","binding":"shop.provider.values:Element"},
        {"kind":"alias","name":"Other","binding":"shop.provider.values:Other"},
        {"kind":"opaque","name":"Concrete","binding":"shop.provider.values:Concrete"}
    ]);
    let mut consumer = node("consumer");
    consumer["requires"] = json!([{
        "component":"provider","rationale":"Name the XML element.","through":[],
        "uses":[{"type":"Element","members":[]}]
    }]);
    let source = format!("from typing import TypeAlias\nfrom collections.abc import Callable\nfrom lxml import etree\n{definition}\nOther: TypeAlias = str\n");
    let source = if facade {
        fs::write(repo.join("shop/provider/origin.py"), source).unwrap();
        "from shop.provider.origin import Element, Other\n__all__ = ['Element', 'Other']\n"
            .to_owned()
    } else {
        source
    };
    let frame = value_frame(&repo, root, provider, consumer, source, imported);
    assert_eq!(
        frame["rules"]["REQ"][1], expected,
        "{name} facade={facade} import={imported}: {}",
        frame["reason"]
    );
    frame
}

fn value_frame(
    repo: &std::path::Path,
    root: serde_json::Value,
    provider: serde_json::Value,
    consumer: serde_json::Value,
    source: String,
    imported: &str,
) -> serde_json::Value {
    for (path, content) in [
        (
            "archkeel.toml",
            "[scan]\nlanguage = 'python'\nroots = ['shop']\nnamespace = 'shop'\n".to_owned(),
        ),
        (".archkeel.json", root.to_string()),
        ("shop/__init__.py", String::new()),
        ("shop/provider/.archkeel.json", provider.to_string()),
        ("shop/provider/__init__.py", String::new()),
        ("shop/provider/values.py", source),
        ("shop/consumer/.archkeel.json", consumer.to_string()),
        ("shop/consumer/__init__.py", String::new()),
        (
            "shop/consumer/use_value.py",
            format!("from shop.provider.values import {imported}\n"),
        ),
    ] {
        let path = repo.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    frame(&request(repo)).0
}
