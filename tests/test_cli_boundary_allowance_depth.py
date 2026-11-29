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

PROTOCOL = (
    "class Client(Protocol):\n"
    "    def rows(self, table: str, /) -> {annotation}: ...\n"
)
PROTOCOL_IMPORT = "from typing import Protocol\n"


def verdict(release_core: Path, tmp_path: Path, plant: Plant, premise: bool = False) -> str:
    root = project(tmp_path / "p", plant)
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
    body = (
        "def f(a: list[tuple[object, ...]], b: list[tuple[object, ...]]) -> int:\n"
        "    return 1\n"
    )
    allowed = (allow("f", "a", "list[tuple[object, ...]]", container_depth=2),)
    plant = Plant(facade(body, "'f'"), "FAIL", allowed=allowed)
    assert verdict(release_core, tmp_path, plant) == "FAIL"


def test_a_root_allowance_does_not_cover_the_leaf_of_a_dto_field(
    release_core: Path, tmp_path: Path
) -> None:
    """The walk of a dataclass restarts the depth at 0; a selector without `field_path` must not
    reach the field."""
    body = (
        "@dataclass\nclass Order:\n    value: object\n\n\n"
        "def f(a: Order) -> int:\n    return 1\n"
    )
    imports = "from dataclasses import dataclass\n"
    allowed = (allow("f", "a", "Order"),)
    plant = Plant(facade(body, "'f', 'Order'", imports), "FAIL", allowed=allowed)
    assert verdict(release_core, tmp_path, plant, premise=True) == "FAIL"
