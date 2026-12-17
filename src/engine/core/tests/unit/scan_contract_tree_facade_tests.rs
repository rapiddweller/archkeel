// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{fs, json, node, request};
use crate::scan::tests::{fixture_repository, frame};

fn invalid_alias(name: &str, setup: &str, expression: &str) {
    let source = format!("{setup}\nElement: TypeAlias = {expression}");
    for facade in [false, true] {
        super::literals::check_alias_import(name, &source, "Element", "UNKNOWN", facade);
    }
}

#[test]
fn alias_leaf_cannot_become_a_subscription_head() {
    let setup = "from typing import TypeVar\nT = TypeVar('T')\nX: TypeAlias = T";
    invalid_alias("leaf-head", setup, "X[int]");
    invalid_alias(
        "chain-head",
        &format!("{setup}\nY: TypeAlias = X"),
        "Y[int]",
    );
}

#[test]
fn alias_callable_requires_a_parameter_list_or_specification() {
    invalid_alias("callable-key", "", "list[Callable[int, int]]");
    invalid_alias("callable-binding", "X = Callable[int, int]", "list[X]");
    invalid_alias(
        "callable-typing",
        "import typing",
        "typing.Callable[int, int]",
    );
    invalid_alias(
        "callable-variable",
        "from typing import TypeVar\nT = TypeVar('T')",
        "Callable[T, int]",
    );
}

#[test]
fn alias_union_requires_at_least_one_type() {
    invalid_alias(
        "union-empty",
        "from typing import Union\nX = Union[()]",
        "list[X]",
    );
    invalid_alias("union-direct", "import typing as t", "t.Union[()]");
}

#[test]
fn alias_optional_rejects_a_tuple_key() {
    invalid_alias(
        "optional-key",
        "from typing import Optional\nX = Optional[int,]",
        "list[X]",
    );
    invalid_alias(
        "optional-direct",
        "from typing import Optional as O",
        "O[int,]",
    );
}

#[test]
fn alias_unpack_rejects_a_tuple_key() {
    invalid_alias(
        "unpack-key",
        "from typing import Unpack\nX = Unpack[int,]",
        "list[X]",
    );
    invalid_alias(
        "unpack-direct",
        "from typing import Unpack",
        "tuple[Unpack[int,]]",
    );
}

#[test]
fn alias_compound_head_needs_its_own_proof() {
    invalid_alias(
        "tuple-head",
        "from typing import TypeVar\nT = TypeVar('T')",
        "(T,)[int]",
    );
    invalid_alias("applied-head", "", "list[int][int]");
    invalid_alias("builtin-head", "", "int[int]");
    invalid_alias("class-head", "class X: pass", "X[int]");
}

#[test]
fn dotted_module_alias_can_equal_the_package_root() {
    for (name, alias, head) in [
        ("implicit-root", "", "collections.abc.Iterable"),
        ("explicit-root", " as collections", "collections.Iterable"),
    ] {
        let source = format!("import collections.abc{alias}\nElement: TypeAlias = {head}[str]");
        for facade in [false, true] {
            super::literals::check_alias_import(name, &source, "Element", "PASS", facade);
        }
    }
    invalid_alias(
        "implicit-no-abc",
        "import collections.abc",
        "collections.Iterable[str]",
    );
    invalid_alias(
        "explicit-double-abc",
        "import collections.abc as collections",
        "collections.abc.Iterable[str]",
    );
}

#[test]
fn external_generic_alias_keeps_its_head_role() {
    for assignment in ["X = typing.List", "X: TypeAlias = typing.List"] {
        let source = format!("import typing\n{assignment}\nElement: TypeAlias = X[int]");
        for facade in [false, true] {
            super::literals::check_alias_import("list-head", &source, "Element", "PASS", facade);
        }
    }
}

#[test]
fn collection_heads_need_an_intact_package_root() {
    for (name, value, usage) in [
        ("abc-head", "cabc.Iterable", "X[int]"),
        ("abc-call", "cabc.Callable[[int], str]", "list[X]"),
        ("typing-call", "typing.Callable[[int], str]", "list[X]"),
    ] {
        let body = format!("import collections.abc as cabc\nimport typing\nX = {value}\nElement: TypeAlias = {usage}");
        let clean = format!("import collections\n{body}");
        let escaped =
            format!("import collections\nfrom vendor import expose\nexpose(collections)\n{body}");
        for facade in [false, true] {
            super::literals::check_alias_import(name, &clean, "Element", "PASS", facade);
            super::literals::check_alias_import(name, &escaped, "Element", "UNKNOWN", facade);
        }
    }
}

#[test]
fn external_generic_alias_needs_an_intact_head_and_valid_key() {
    let escaped = "import collections\nfrom vendor import expose\nexpose(collections)\nimport collections.abc as cabc";
    invalid_alias("escaped-direct", escaped, "cabc.Iterable[str]");
    let exposed = "import typing\nfrom vendor import expose\nexpose(typing)";
    invalid_alias("escaped-list", exposed, "typing.List[str]");
    invalid_alias("escaped-tuple", exposed, "typing.Tuple[str, ...]");
    for (name, setup, expression) in [
        ("direct-write", "typing.List = int", "typing.List[int]"),
        ("direct-key", "", "typing.List[int, str]"),
        ("list-applied", "X = typing.List[int]", "X[str]"),
        ("list-key", "X = typing.List", "X[int, str]"),
        ("list-write", "typing.List = int\nX = typing.List", "X[int]"),
        (
            "list-escape",
            "def expose(x): pass\nX = typing.List\nexpose(X)",
            "X[int]",
        ),
        ("list-opaque", "X = typing.Any", "X[int]"),
    ] {
        invalid_alias(name, &format!("import typing\n{setup}"), expression);
    }
}

#[test]
fn python_alias_operand_kinds_at_both_ports() {
    let typing =
        "from typing import TypeVar, ParamSpec, TypeVarTuple, Unpack, NewType, Union, Optional";
    for (name, setup, expression) in [
        ("variable", "T = TypeVar('T')", "list[T]"),
        ("parameter", "T = TypeVar('T')", "Callable[[T], int]"),
        ("optional-variable", "T = TypeVar('T')", "Optional[T]"),
        ("union-variable", "T = TypeVar('T')", "Union[T, str]"),
        (
            "qualified",
            "import typing as t\nT = t.TypeVar('T')",
            "list[T]",
        ),
        ("params", "P = ParamSpec('P')", "Callable[P, int]"),
        (
            "params-alias",
            "P = ParamSpec('P')\nX: TypeAlias = P",
            "Callable[X, int]",
        ),
        ("params-any", "", "Callable[..., int]"),
        (
            "alias-leaf",
            "T = TypeVar('T')\nX: TypeAlias = T",
            "list[X]",
        ),
        (
            "alias-head",
            "X: TypeAlias = list\nY: TypeAlias = X",
            "Y[int]",
        ),
        ("union-single", "", "Union[int,]"),
        ("variadic", "Ts = TypeVarTuple('Ts')", "tuple[Unpack[Ts]]"),
        ("nominal", "Id = NewType('Id', int)", "list[Id]"),
        ("implicit", "X = list[int]", "tuple[X, ...]"),
        ("explicit", "X: TypeAlias = int", "list[X]"),
        ("class", "class X: pass", "X"),
        ("nullable", "", "int | None"),
        ("generic", "", "dict[str, list[int]]"),
        (
            "mapping-union",
            "from collections.abc import Mapping\nfrom collections import OrderedDict\nfrom dataclasses import field\ncache = field(default_factory=OrderedDict)\nclass SnapshotIdentity: pass\ndef modules(topology): return topology.modules",
            "SnapshotIdentity | tuple[SnapshotIdentity, Mapping[str, str]] | None",
        ),
        ("union", "", "Union[int, str]"),
        ("optional", "", "Optional[str]"),
        ("callable", "", "Callable[[int], str]"),
    ] {
        let source = format!("{typing}\n{setup}\nElement: TypeAlias = {expression}");
        for facade in [false, true] {
            super::literals::check_alias_import(name, &source, "Element", "PASS", facade);
        }
    }
}

#[test]
fn unproven_typing_operands_stay_unknown_at_both_ports() {
    for (name, setup, expression) in [
        (
            "shadow",
            "def TypeVar(name): return Any\nT = TypeVar('T')",
            "list[T]",
        ),
        (
            "late",
            "from typing import TypeVar",
            "list[T]\nT = TypeVar('T')",
        ),
        (
            "mutation",
            "from typing import TypeVar\nTypeVar.__new__ = lambda *a: Any\nT = TypeVar('T')",
            "list[T]",
        ),
        (
            "bound",
            "from typing import TypeVar\nT = TypeVar('T', bound=Any)",
            "list[T]",
        ),
        (
            "params",
            "from typing import ParamSpec\nP = ParamSpec('P', bound=Any)",
            "Callable[P, int]",
        ),
        (
            "nominal",
            "from typing import NewType\nId = NewType('Id', list[Any])",
            "list[Id]",
        ),
        (
            "missing",
            "from typing import NewType\nId = NewType('Id', Missing)",
            "list[Id]",
        ),
        ("implicit", "X = list[Any]", "tuple[X, ...]"),
        (
            "escape",
            "from typing import TypeVar\ndef expose(t): t.changed = True\nT = TypeVar('T')\nexpose(T)",
            "list[T]",
        ),
        (
            "unknown-key",
            "from typing import TypeVar\nclass Box:\n    def __getitem__(self, t): return t\nT = TypeVar('T')\nX: object = Box()[T]",
            "list[T]",
        ),
        (
            "subscription",
            "from typing import TypeVar\nT = TypeVar('T')",
            "T[int]",
        ),
        ("forward", "", "'Missing'"),
    ] {
        let source = format!("from typing import Any\n{setup}\nElement: TypeAlias = {expression}");
        for facade in [false, true] {
            super::literals::check_alias_import(name, &source, "Element", "UNKNOWN", facade);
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
        let name = format!("alias-route-{name}");
        for facade in [false, true] {
            super::literals::check_alias_import(&name, &source, "Element", expected, facade);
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
