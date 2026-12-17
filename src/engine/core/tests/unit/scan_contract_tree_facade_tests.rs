// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{fs, json, node, request};
use crate::scan::tests::{fixture_repository, frame};

#[test]
fn alias_grants_check_bindings_without_evaluating_types() {
    for (name, source) in [
        ("literal-union", "Element: TypeAlias = None | None"),
        (
            "list-arity",
            "import typing\nElement: TypeAlias = typing.List[int, str]",
        ),
        (
            "builtin-metadata",
            "from typing import Annotated\nElement: TypeAlias = Annotated[int, len]",
        ),
        (
            "written-class",
            "class X: pass\nElement: TypeAlias = X[int]",
        ),
        (
            "written-variable",
            "from typing import TypeVar\nT = TypeVar('T')\nElement: TypeAlias = T[int]",
        ),
        (
            "written-assignment",
            "import typing\nX = typing.List\nElement: TypeAlias = X[int, str]",
        ),
        (
            "alias-chain",
            "X: TypeAlias = list\nY: TypeAlias = X\nElement: TypeAlias = Y[int]",
        ),
    ] {
        for facade in [false, true] {
            super::literals::check_alias_import(name, source, "Element", "PASS", facade);
            super::literals::check_alias_import(name, source, "Other", "FAIL", facade);
        }
    }
}

#[test]
fn a_handoff_before_rebinding_keeps_the_scanned_module_window() {
    for (module, cause) in [
        ("typing", "dynamic_import: typing"),
        ("shop.provider.models", "escaped_value:"),
    ] {
        let source = format!("from vendor import expose\nimport {module} as impl; expose(impl); impl = None\nfrom typing import List\nElement: TypeAlias = List[int]");
        let result = super::literals::check_alias_import(
            "handoff-rebind",
            &source,
            "Element",
            "PASS",
            false,
        );
        let windows = &result["windows"]["WINDOWS-ACCEPTED"];
        assert_eq!(
            result["rules"]["WINDOWS-ACCEPTED"][1], "FAIL",
            "{module}: {windows}"
        );
        assert!(
            windows
                .as_array()
                .unwrap()
                .iter()
                .any(|w| w["line"] == 5 && w["cause"].as_str().unwrap().starts_with(cause)),
            "{module}: {windows}"
        );
    }
}

#[test]
fn explorer_keeps_each_alias_operand_after_a_gap() {
    let repo = fixture_repository("alias-evidence", "S-python-open-contract");
    fs::write(repo.join("src/app/values.py"), "from typing import TypeAlias, Any as Hidden\nfrom pathlib import Path as File\nElement: TypeAlias = tuple[Missing, File, Hidden, Later, File]\nclass Later: pass\n").unwrap();
    let mut scan = request(&repo);
    scan["mode"] = json!("discovery");
    scan["explorer"] = json!(true);
    let result = frame(&scan).0;
    let symbols = &result["explorer"][0]["symbols"];
    let alias = symbols
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["qualified_name"] == "app.values.Element")
        .expect("written alias");
    assert_eq!(alias["alias"], "tuple[Missing, File, Hidden, Later, File]");
    let rows = alias["alias_operands"].as_array().unwrap();
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[0]["binding"], "builtins.tuple");
    assert_eq!(rows[1]["gap"], "missing name");
    assert_eq!(rows[2]["binding"], "pathlib.Path");
    assert_eq!(rows[2]["status"], "resolved");
    assert_eq!(rows[3]["gap"], "opaque operand");
    assert_eq!(rows[4]["gap"], "late binding");
    assert_eq!(rows[4]["status"], "unresolved");
    assert_eq!(rows[5]["written"], "File");
    assert_eq!(rows[5]["line"], 3);
    assert_ne!(rows[5]["column"], rows[2]["column"]);
}

#[test]
fn reexported_module_keeps_the_alias_at_both_ports() {
    let source = "from . import models as models\nElement: TypeAlias = models.X | str";
    for facade in [false, true] {
        super::literals::check_alias_import(
            "alias-reexported-module",
            source,
            "Element",
            "PASS",
            facade,
        );
    }
}

#[test]
fn module_qualified_nested_class_keeps_the_alias_at_both_ports() {
    for facade in [false, true] {
        for (name, source) in [
            ("nested-module", "from . import models\nElement: TypeAlias = models.Outer.Inner | str"),
            ("nested-import", "from .models import Outer\nElement: TypeAlias = Outer.Inner | str"),
            ("nested-dotted", "import shop.provider.models\nElement: TypeAlias = shop.provider.models.Outer.Inner | str"),
        ] {
            let name = format!("alias-qualified-{name}");
            super::literals::check_alias_import(&name, source, "Element", "PASS", facade);
        }
    }
}

#[test]
fn python_alias_operand_routes_at_both_ports() {
    for (name, import, operand, expected) in [
        ("scanned", "from .models import X", "X", "PASS"),
        (
            "scanned-facade",
            "from .api import Public",
            "Public",
            "PASS",
        ),
        ("external", "from pathlib import Path", "Path", "PASS"),
        (
            "external-facade",
            "from .models import Path",
            "Path",
            "PASS",
        ),
        (
            "renamed-chain",
            "from .api import File as Local",
            "Local",
            "PASS",
        ),
        ("star", "from .models import *", "X", "UNKNOWN"),
        ("module", "from . import models", "models.Path", "PASS"),
        ("module-chain", "from . import api", "api.File", "PASS"),
        (
            "local-module",
            "from .api import models",
            "models.X",
            "PASS",
        ),
        (
            "local-module-chain",
            "from . import api",
            "api.models.X",
            "PASS",
        ),
        (
            "external-module",
            "from .models import paths",
            "paths.Path",
            "PASS",
        ),
        (
            "external-module-chain",
            "from . import api",
            "api.paths.Path",
            "PASS",
        ),
        ("nested", "from . import api", "api.Wrapper.Inner", "PASS"),
        (
            "missing",
            "from .models import Missing",
            "Missing",
            "UNKNOWN",
        ),
        (
            "missing-member",
            "from . import api",
            "api.models.Missing",
            "UNKNOWN",
        ),
        (
            "missing-nested",
            "from . import api",
            "api.Wrapper.Missing",
            "UNKNOWN",
        ),
        ("opaque", "from .models import Opaque", "Opaque", "UNKNOWN"),
        (
            "opaque-chain",
            "from .api import Hidden",
            "Hidden",
            "UNKNOWN",
        ),
        (
            "opaque-member",
            "from . import api",
            "api.Hidden",
            "UNKNOWN",
        ),
        (
            "star-missing",
            "from .models import *",
            "Missing",
            "UNKNOWN",
        ),
        ("star-opaque", "from .models import *", "Opaque", "UNKNOWN"),
    ] {
        let source = format!("{import}\nElement: TypeAlias = {operand} | str");
        for facade in [false, true] {
            super::literals::check_alias_import(name, &source, "Element", expected, facade);
        }
    }
}

#[test]
fn python_facade_grants_need_a_bound_origin() {
    for guard in [
        "",
        "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    ",
    ] {
        for (origin, names, access, rule) in [
            ("class Other: pass\n", "Page", Some("undecided"), "UNKNOWN"),
            ("", "Page", Some("undecided"), "UNKNOWN"),
            (
                "class Page: pass\ndel Page\n",
                "Page",
                Some("undecided"),
                "UNKNOWN",
            ),
            (
                "class Page:\n    skip: int\n",
                "Page",
                Some("covered"),
                "PASS",
            ),
            ("class Other: pass\n", "load", Some("undecided"), "UNKNOWN"),
            ("", "load", Some("undecided"), "UNKNOWN"),
            (
                "def load(): pass\ndel load\n",
                "load",
                Some("undecided"),
                "UNKNOWN",
            ),
            ("def load(): pass\n", "load", Some("covered"), "PASS"),
            // `uses` omits `Other`, so only the rule failure reports it, with no access row.
            ("class Other: pass\n", "Other", None, "FAIL"),
            (
                "class Other: pass\n",
                "Page, Other",
                Some("undecided"),
                "FAIL",
            ),
            (
                "class Other: pass\n",
                "load, Other",
                Some("undecided"),
                "FAIL",
            ),
        ] {
            let repo = fixture_repository("facade-origin", "S-python-open-contract");
            let mut app = node("app");
            app["rules"] = json!([{"id":"DEP","kind":"complete_requires","provenance":["README.md"],
                "decided_by":"architect","rationale":"Only grant exact bindings."}]);
            let mut lib = node("lib");
            lib["types"] = json!([
                {"kind":"record","name":"Page","binding":"app.lib.api:Page",
                 "fields":[{"name":"skip","type":"integer"}]},
                {"kind":"opaque","name":"Other","binding":"app.lib.api:Other"}
            ]);
            lib["provides"] = json!([{"id":"api","operations":[
                {"name":"load","binding":"app.lib.api:load"}
            ]}]);
            let mut cli = node("cli");
            cli["requires"] = json!([{"component":"lib","through":["api.load"],
                "uses":[{"type":"Page","members":[]}],"rationale":"Load a page."}]);
            for (path, content) in [
                (".archkeel.json", app.to_string()),
                ("src/app/lib/.archkeel.json", lib.to_string()),
                ("src/app/lib/__init__.py", String::new()),
                ("src/app/lib/data.py", origin.to_owned()),
                (
                    "src/app/lib/api.py",
                    format!("from app.lib.data import {names}\n"),
                ),
                ("src/app/cli/.archkeel.json", cli.to_string()),
                ("src/app/cli/__init__.py", String::new()),
                (
                    "src/app/cli/use.py",
                    format!("{guard}from app.lib.api import {names}\n"),
                ),
            ] {
                let file = repo.join(path);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, content).unwrap();
            }
            let result = frame(&request(&repo)).0;
            let items = &result["verification"]["access_conformance"]["items"];
            assert_eq!(
                result["rules"]["DEP"][1], rule,
                "{guard}{names}: {origin} {items} {}",
                result["rule_holds"]
            );
            assert_access(items, names, access);
            if rule == "FAIL" {
                assert_eq!(
                    result["details"]["DEP"][0]["target"], "app.lib.api:Other",
                    "{}",
                    result["details"]
                );
            }
        }
    }
}

fn assert_access(items: &serde_json::Value, names: &str, access: Option<&str>) {
    let binding = format!("app.lib.api:{}", names.split(',').next().unwrap());
    let verdicts: Vec<_> = items
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["source_component"] == "cli" && row["observed_binding"] == binding)
        .map(|row| row["verdict"].as_str().unwrap())
        .collect();
    assert_eq!(verdicts, access.as_slice(), "{items}");
}
