// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::annotation_held;

#[test]
fn unpacked_receivers_and_replaced_typing_helpers_keep_the_hold() {
    let enumeration = "from enum import Enum\nclass Value(Enum): A = 1";
    for assignment in [
        "Meta, = (EnumType,)",
        "[[Meta]] = [(EnumType,)]",
        "pair = (EnumType, int)\nMeta, *_ = pair",
    ] {
        let change = format!("from typing import Any\nfrom enum import EnumType\n{assignment}\nMeta.__or__ = lambda cls, other: Any");
        assert!(
            annotation_held(
                "3.12.0",
                enumeration,
                "Value | None",
                &[("src/app/change.py", &change)]
            ),
            "{assignment}"
        );
    }
    for alias in ["Annotated[int, 'tag']", "Callable[[int], str]"] {
        let source = format!("from typing import Annotated, Callable\nValue = {alias}");
        for change in [
            "import typing\ntyping._type_check = lambda *a, **k: typing.Any",
            "import typing as t\nsetattr(t, '_type_convert', lambda *a: t.Any)",
            "from typing import _type_check as check\ncheck.custom = True",
        ] {
            assert!(
                annotation_held("3.12.0", &source, "Value", &[("src/app/change.py", change)]),
                "{alias}: {change}"
            );
        }
    }
}

#[test]
fn any_write_to_a_standard_dependency_blocks_its_proof_across_files() {
    let enumeration = "from enum import Enum\nclass Value(Enum): A = 1";
    let variable = "from typing import TypeVar\nValue = TypeVar('Value')";
    for (provider, change) in [
        (enumeration, "from enum import EnumType\nEnumType.__or__ = lambda cls, other: Any"),
        (variable, "from typing import TypeVar\nTypeVar.__new__ = lambda cls, *args, **kwargs: Any"),
        (enumeration, "import enum as e\ne.EnumType.__ror__ = lambda cls, other: Any"),
        (enumeration, "from enum import EnumType as Meta\nsetattr(Meta, 'custom', 1)"),
        (variable, "from typing import TypeVar as T\nAlias = T\ndel Alias.__new__"),
        (variable, "import typing as t\ndelattr(t.TypeVar, 'custom')"),
        (variable, "from builtins import setattr as put\nfrom typing import TypeVar as T\nput(T, 'custom', 1)"),
        (enumeration, "from enum import EnumMeta as M\nother = M\nother.custom = 1"),
    ] {
        let change = format!("from typing import Any\n{change}");
        assert!(annotation_held("3.11.0",provider,"Value | None",&[("src/app/change.py",&change)]),"{change}");
    }
    assert!(!annotation_held(
        "3.11.0",
        variable,
        "Value",
        &[(
            "src/app/change.py",
            "class Other: pass\nOther.__new__ = factory"
        )]
    ));
}
