// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::annotation_held;

#[test]
fn dataclass_fields_keep_their_arity_check() {
    for (field, held) in [("typing.List[int]", false), ("typing.List[int, str]", true)] {
        let source = format!("import typing\nfrom dataclasses import dataclass\n@dataclass\nclass Value:\n    x: {field}");
        assert_eq!(
            annotation_held("3.11.0", &source, "Value", &[]),
            held,
            "{field}"
        );
    }
}

#[test]
fn composed_aliases_need_every_part() {
    let source = "from .facade import Item\nPair = tuple[Item, int]\nValue = list[Pair] | None";
    let facade = ("src/app/facade.py", "from .items import Row as Item");
    for (row, held) in [
        ("class Row: pass", false),
        ("class Row(int): pass", false),
        ("class Row(int, str): pass", true),
        ("from typing import Any\nRow = list[Any]", true),
        ("class Row(metaclass=M): pass", true),
        ("class Row:\n    def __ror__(cls,x): return Any", true),
        ("from .types import Value as Row", true),
        ("class Row: pass\nRow = opaque()", true),
    ] {
        assert_eq!(
            annotation_held(
                "3.11.0",
                source,
                "Value",
                &[facade, ("src/app/items.py", row)]
            ),
            held,
            "{row}"
        );
    }
}

#[test]
fn a_relative_facade_needs_a_stable_class() {
    let source = "from app.api import Base\nclass Value(Base): pass";
    let base = ("src/app/api/base.py", "class Root: pass");
    for (route, held) in [
        ("from .base import Root as Base", false),
        ("from .base import Root as Base\nBase = other", true),
        ("from .missing import Root as Base", true),
        ("from ..types import Value as Base", true),
    ] {
        assert_eq!(
            annotation_held(
                "3.11.0",
                source,
                "Value | int",
                &[base, ("src/app/api/__init__.py", route)]
            ),
            held,
            "{route}"
        );
    }
}

#[test]
fn field_defaults_need_a_verified_constructor_or_member() {
    let source = "from dataclasses import dataclass\nfrom .codes import Level\n@dataclass(frozen=True)\nclass Value:\n    severity: Level = Level.ERROR\n    flags: frozenset[str] = frozenset()";
    let codes = (
        "src/app/codes.py",
        "from enum import StrEnum\nclass Level(StrEnum):\n    ERROR = 'error'",
    );
    assert!(!annotation_held("3.11.0", source, "Value", &[codes]));
    for bad in [
        source.replace("severity: Level", "Level: int = 0\n    severity: int"),
        source.replace(
            "flags: frozenset[str]",
            "frozenset: int = 0\n    flags: int",
        ),
        source.replace("Level.ERROR", "Level.UNKNOWN"),
        format!("frozenset = factory\n{source}"),
        source.replace("frozenset()", "frozenset(opaque())"),
    ] {
        assert!(annotation_held("3.11.0", &bad, "Value", &[codes]));
    }
}

#[test]
fn eager_aliases_need_an_earlier_binding_even_with_postponed_annotations() {
    for prefix in ["", "from __future__ import annotations\n"] {
        for binding in [
            "Pair = tuple[int, str]",
            "class Pair: pass",
            "from decimal import Decimal as Pair",
        ] {
            let early = format!("{prefix}{binding}\nValue = list[Pair]");
            let late = format!("{prefix}Value = list[Pair]\n{binding}");
            assert!(!annotation_held("3.12.0", &early, "Value", &[]), "{early}");
            assert!(annotation_held("3.12.0", &late, "Value", &[]), "{late}");
        }
    }
}

#[test]
fn an_enum_default_needs_an_ordinary_member_namespace() {
    let source = "from dataclasses import dataclass\nfrom .codes import Level\n@dataclass\nclass Value:\n    severity: Level = Level.ERROR";
    for (binding, held) in [
        ("", false),
        ("__hash__ = None", true),
        ("_ignore_ = 'ERROR'", true),
        ("def _missing_(cls, value): pass", true),
        (
            "def _generate_next_value_(name, start, count, last): pass",
            true,
        ),
        ("def __init_subclass__(cls): pass", true),
    ] {
        let codes = format!(
            "from enum import Enum\nclass Level(Enum):\n    {binding}\n    ERROR = 'error'"
        );
        assert_eq!(
            annotation_held("3.11.0", source, "Value", &[("src/app/codes.py", &codes)]),
            held,
            "{binding}"
        );
    }
}

#[test]
fn eager_bases_and_imports_need_available_bindings() {
    let items = ("src/app/items.py", "class Row: pass");
    for import in [
        "from .items import Row as Base",
        "from app.items import Row as Base",
    ] {
        let before = format!("{import}\nclass Value(Base): pass");
        let after = format!("class Value(Base): pass\n{import}");
        assert!(!annotation_held("3.11.0", &before, "Value", &[items]));
        assert!(annotation_held("3.11.0", &after, "Value", &[items]));
    }
    let source = "from .facade import Item\nPair = tuple[int, str]\nValue = list[Item]";
    let path = "src/app/facade.py";
    for (facade, held) in [
        ("Item = tuple[int, str]", false),
        ("from .types import Pair as Item", true),
    ] {
        assert_eq!(
            annotation_held("3.11.0", source, "Value", &[(path, facade)]),
            held
        );
    }
}

#[test]
fn importing_a_submodule_runs_its_package_first() {
    let source = "from .sub.items import Row\nPair = tuple[int, str]\nValue = list[Row]";
    let items = ("src/app/sub/items.py", "class Row: pass");
    for (init, held) in [
        ("from .items import Row", false),
        ("from ..types import Pair", true),
    ] {
        assert_eq!(
            annotation_held(
                "3.11.0",
                source,
                "Value",
                &[items, ("src/app/sub/__init__.py", init)]
            ),
            held,
            "{init}"
        );
    }
}

#[test]
fn enum_values_must_work_with_the_declared_base() {
    for (base, members, held) in [
        ("StrEnum", "A = 1", true),
        ("Enum", "mro = 1", true),
        ("Enum", "A = 1\n    A = 2", true),
        ("IntEnum", "A = 'bad'", true),
        ("StrEnum", "A = 'a'\n    B = 'b'", false),
        ("StrEnum", "A = 'a'\n    B = 'a'", true),
        ("IntEnum", "A = 1\n    B = 2", false),
        ("IntEnum", "A = 1\n    B = 1", true),
    ] {
        let source = format!(
            "from enum import {base} as Base, unique\n@unique\nclass Value(Base):\n    {members}"
        );
        assert_eq!(
            annotation_held("3.11.0", &source, "Value", &[]),
            held,
            "{source}"
        );
    }
}

#[test]
fn required_fields_can_follow_defaults_only_when_keyword_only() {
    for (options, held) in [
        ("", true),
        ("(kw_only=False)", true),
        ("(kw_only=True)", false),
    ] {
        let source = format!("from dataclasses import dataclass\n@dataclass{options}\nclass Value:\n    x: int = 1\n    y: int");
        assert_eq!(
            annotation_held("3.11.0", &source, "Value", &[]),
            held,
            "{source}"
        );
    }
}
