# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1670: an exact `boundary_types` allowance selects one broad leaf by its `container_depth`.

The selector names the qualified name, the position, the complete annotation and the depth. It
removes the one broad leaf (`object` or a mapping) at that depth. A wrong depth, a wrong annotation
and a depth with two broad leaves remove nothing, so the finding stays.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from boundary_types_plants import Plant, allow, facade
from boundary_types_sources import RULE, project
from test_cli_boundary_types import use_standard_library_premise
from test_cli_core_only_scan import command

PROTOCOL = "class Client(Protocol):\n    def rows(self, table: str, /) -> {annotation}: ...\n"
PROTOCOL_IMPORT = "from typing import Protocol\n"


def verdict(
    release_core: Path, tmp_path: Path, plant: Plant, premise: bool = False, python: str = "3.11"
) -> str:
    root = project(tmp_path / "p", plant)
    # `type X = ...` is a syntax error below 3.12: the file would be outside the scan.
    pyproject = root / "pyproject.toml"
    pyproject.write_text(pyproject.read_text().replace(">=3.11", f">={python}"))
    if premise:
        use_standard_library_premise(root)
    result = json.loads(command(release_core, root, "--json").stdout)
    assert "refusal" not in result, result
    return str(result["frame"]["rules"][RULE][1])


def client(annotation: str, *allowed: dict) -> Plant:
    body = PROTOCOL.format(annotation=annotation)
    return Plant(facade(body, "'Client'", PROTOCOL_IMPORT), "OPEN", allowed=allowed)


def rows(annotation: str, **more: object) -> dict:
    return allow("Client.rows", "return", annotation, **more)


@pytest.mark.parametrize(
    ("annotation", "allowed", "expected"),
    [
        # #2220: the tuple element at depth 2.
        ("list[tuple[object, ...]]", [rows("list[tuple[object, ...]]", container_depth=2)], "PASS"),
        ("list[tuple[object, ...]]", [], "FAIL"),
        ("list[tuple[int, ...]]", [], "PASS"),
        # The same selector works for the cell of a map.
        (
            "list[dict[str, object]]",
            [
                rows("list[dict[str, object]]", container_depth=1),
                rows("list[dict[str, object]]", container_depth=2),
            ],
            "PASS",
        ),
        # Counter-examples: each keeps the finding.
        ("list[tuple[object, ...]]", [rows("list[tuple[object, ...]]", container_depth=1)], "FAIL"),
        ("list[tuple[object, ...]]", [rows("list[tuple[object, ...]]", container_depth=3)], "FAIL"),
        ("list[tuple[object, ...]]", [rows("list[tuple[object, ...]]")], "FAIL"),
        (
            "list[tuple[object, ...]]",
            [rows("list[tuple[object, int]]", container_depth=2)],
            "FAIL",
        ),
        (
            "list[tuple[object, object]]",
            [rows("list[tuple[object, ...]]", container_depth=2)],
            "FAIL",
        ),
        # Two broad leaves at one depth are ambiguous: the selector removes neither.
        (
            "list[tuple[object, object]]",
            [rows("list[tuple[object, object]]", container_depth=2)],
            "FAIL",
        ),
        # A selector for the map cell does not allow the map.
        ("list[dict[str, object]]", [rows("list[dict[str, object]]", container_depth=2)], "FAIL"),
    ],
)
def test_a_container_depth_selects_one_broad_leaf(
    release_core: Path, tmp_path: Path, annotation: str, allowed: list[dict], expected: str
) -> None:
    assert verdict(release_core, tmp_path, client(annotation, *allowed)) == expected


def test_an_allowance_of_another_position_does_not_cover_the_tuple(
    release_core: Path, tmp_path: Path
) -> None:
    body = "def f(a: list[tuple[object, ...]], b: list[tuple[object, ...]]) -> int:\n    return 1\n"
    allowed = (allow("f", "a", "list[tuple[object, ...]]", container_depth=2),)
    plant = Plant(facade(body, "'f'"), "FAIL", allowed=allowed)
    assert verdict(release_core, tmp_path, plant) == "FAIL"


def test_a_root_allowance_does_not_cover_the_leaf_of_a_dto_field(
    release_core: Path, tmp_path: Path
) -> None:
    """The walk of a dataclass restarts the depth at 0; a selector without `field_path` must not
    reach the field."""
    body = (
        "@dataclass\nclass Order:\n    value: object\n\n\ndef f(a: Order) -> int:\n    return 1\n"
    )
    imports = "from dataclasses import dataclass\n"
    allowed = (allow("f", "a", "Order"),)
    plant = Plant(facade(body, "'f', 'Order'", imports), "FAIL", allowed=allowed)
    assert verdict(release_core, tmp_path, plant, premise=True) == "FAIL"


# AD-1670 / #2222: a type alias that one plain statement of a module body binds is read through its
# body. The selector names the written annotation (`list[Row]`), not the body.
ALIAS_FORMS = {
    "type-alias": "from typing import TypeAlias\nRow: TypeAlias = dict[str, object]\n",
    "plain": "Row = dict[str, object]\n",
    "pep-695": "type Row = dict[str, object]\n",
}
READER = "\n\nclass Reader(Protocol):\n    def read(self) -> list[Row]: ...\n"
FACADE = "from app.contracts import Reader, Row\n\n__all__ = ['Reader', 'Row']\n"


def reader(alias: str, *allowed: dict, imports: str = "", more: dict | None = None) -> Plant:
    contracts = f"from typing import Protocol\n{imports}{alias}{READER}"
    files = {"contracts.py": contracts, **(more or {})}
    return Plant(FACADE, "OPEN", files, allowed)


def selectors(*depths: int) -> list[dict]:
    return [allow("Reader.read", "return", "list[Row]", container_depth=d) for d in depths]


@pytest.mark.parametrize("form", sorted(ALIAS_FORMS))
@pytest.mark.parametrize(
    ("depths", "expected"),
    [
        ((1, 2), "PASS"),
        ((), "FAIL"),
        ((1,), "FAIL"),
        ((2,), "FAIL"),
        ((1, 3), "FAIL"),
    ],
)
def test_an_exact_selector_grants_only_the_selected_leaves_of_an_alias(
    release_core: Path, tmp_path: Path, form: str, depths: tuple[int, ...], expected: str
) -> None:
    plant = reader(ALIAS_FORMS[form], *selectors(*depths))
    python = "3.12" if form == "pep-695" else "3.11"
    assert verdict(release_core, tmp_path, plant, python=python) == expected


def test_a_bare_alias_position_is_read_at_depth_zero(release_core: Path, tmp_path: Path) -> None:
    contracts = (
        "from typing import Protocol\nRow = dict[str, object]\n\n\n"
        "class Reader(Protocol):\n    def read(self) -> Row: ...\n"
    )
    allowed = [
        allow("Reader.read", "return", "Row"),
        allow("Reader.read", "return", "Row", container_depth=1),
    ]
    facade = "from app.contracts import Reader, Row\n\n__all__ = ['Reader', 'Row']\n"
    plant = Plant(facade, "OPEN", {"contracts.py": contracts}, tuple(allowed))
    assert verdict(release_core, tmp_path, plant) == "PASS"
    plant = Plant(facade, "OPEN", {"contracts.py": contracts}, tuple(allowed[:1]))
    assert verdict(release_core, tmp_path / "again", plant) == "FAIL"


def test_an_alias_of_another_module_is_read_when_the_origin_is_unique(
    release_core: Path, tmp_path: Path
) -> None:
    """A name that one plain import binds follows to the one definition, as for a class."""
    plant = reader(
        "",
        *selectors(1, 2),
        imports="from app.shapes import Row\n",
        more={"shapes.py": "Row = dict[str, object]\n"},
    )
    assert verdict(release_core, tmp_path, plant) == "PASS"


@pytest.mark.parametrize(
    "alias",
    [
        # Reassigned: the name has two binders.
        "Row = dict[str, object]\nRow = dict[str, int]\n",
        # Conditional: the binder is not a plain statement of the body.
        "import sys\nif sys.argv:\n    Row = dict[str, object]\nelse:\n    Row = dict[str, int]\n",
        # Bound in a loop or a with block.
        "for Row in [dict[str, object]]:\n    pass\n",
        # A dynamic write into the module namespace.
        "Row = dict[str, object]\nglobals()['Row'] = dict[str, int]\n",
        # A value, not a type.
        "table = [1]\nRow = table[0]\n",
        # A cycle.
        "Row = list[Other]\nOther = list[Row]\n",
        # A generic alias (PEP 695 with parameters).
        "type Row[T] = dict[str, object]\n",
        # An alias with no body that this reading proves.
        "Row = other_call()\n",
    ],
)
def test_an_alias_that_is_not_proven_stays_unknown(
    release_core: Path, tmp_path: Path, alias: str
) -> None:
    plant = reader(alias, *selectors(1, 2))
    assert verdict(release_core, tmp_path, plant, python="3.12") == "UNKNOWN"


def test_an_alias_that_the_repository_rewrites_after_import_stays_unknown(
    release_core: Path, tmp_path: Path
) -> None:
    plant = reader(
        "",
        *selectors(1, 2),
        imports="from app import shapes\nfrom app.shapes import Row\n",
        more={
            "shapes.py": "Row = dict[str, object]\n",
            "writer.py": "from app import shapes\nshapes.Row = dict[str, int]\n",
        },
    )
    assert verdict(release_core, tmp_path, plant) == "UNKNOWN"


def test_a_changed_alias_body_grants_nothing(release_core: Path, tmp_path: Path) -> None:
    plant = reader("Row = dict[str, list[object]]\n", *selectors(1, 2))
    assert verdict(release_core, tmp_path, plant) == "FAIL"


def test_an_allowance_for_another_name_does_not_cover_the_alias(
    release_core: Path, tmp_path: Path
) -> None:
    allowed = [allow("Other.read", "return", "list[Row]", container_depth=d) for d in (1, 2)]
    assert verdict(release_core, tmp_path, reader("Row = dict[str, object]\n", *allowed)) == "FAIL"


@pytest.mark.parametrize(("premise", "expected"), [(False, "UNKNOWN"), (True, "PASS")])
def test_an_alias_body_that_reads_typing_by_name_needs_the_premise(
    release_core: Path, tmp_path: Path, premise: bool, expected: str
) -> None:
    plant = reader(
        "Row = Dict[str, object]\n", *selectors(1, 2), imports="from typing import Dict\n"
    )
    assert verdict(release_core, tmp_path, plant, premise=premise) == expected


def test_aliases_that_repeat_each_other_are_bounded(release_core: Path, tmp_path: Path) -> None:
    """Each alias names the one before it twice: a full walk costs 2**24 reads."""
    lines = ["A0 = tuple[int, int]"]
    lines += [f"A{i} = tuple[A{i - 1}, A{i - 1}]" for i in range(1, 25)]
    body = "\n".join(lines) + "\n\n\ndef f(a: A24) -> int:\n    return 1\n"
    plant = Plant(facade(body, "'f'"), "OPEN")
    assert verdict(release_core, tmp_path, plant) == "UNKNOWN"


@pytest.mark.parametrize(
    ("alias", "allowed", "expected"),
    [
        ("from typing import TypeAlias\nRow: TypeAlias = object\n", [("Row", None)], "PASS"),
        ("from typing import TypeAlias\nRow: TypeAlias = object\n", [], "FAIL"),
        ("from typing import TypeAlias\nRow: TypeAlias = int\n", [], "PASS"),
        (
            "from typing import TypeAlias\nBase: TypeAlias = object\nRow: TypeAlias = Base\n",
            [("Row", None)],
            "PASS",
        ),
        ("from typing import TypeAlias\nRow: TypeAlias = object\n", [("Row", 1)], "FAIL"),
    ],
)
def test_an_alias_with_a_plain_body_and_a_symbol_record_is_read(
    release_core: Path,
    tmp_path: Path,
    alias: str,
    allowed: list[tuple[str, int | None]],
    expected: str,
) -> None:
    contracts = (
        f"from typing import Protocol\n{alias}\n\nclass Reader(Protocol):\n"
        "    def read(self) -> Row: ...\n"
    )
    entries = tuple(
        allow("Reader.read", "return", name, **({} if d is None else {"container_depth": d}))
        for name, d in allowed
    )
    plant = Plant(FACADE, "OPEN", {"contracts.py": contracts}, entries)
    assert verdict(release_core, tmp_path, plant) == expected
