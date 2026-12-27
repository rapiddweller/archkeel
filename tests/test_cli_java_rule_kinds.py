# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Component rules of a Java scan: a written violation is FAIL, everything else stays open."""

import json
from pathlib import Path

import pytest
from contract_projects import project, rule
from contract_tree import node
from test_cli_core_only_scan import command

SCAN = 'language = "java"\nroots = ["src"]\nnamespace = "shop"\n'
RULES = [
    rule("SIBLINGS", "sibling_isolation", members=["shop.a", "shop.b"]),
    rule("CYCLES", "no_component_cycles"),
    rule("REQUIRES", "complete_requires"),
    rule("INTERFACE", "interface_boundary"),
]
GRANT = {
    "component": "b",
    "rationale": "Use it.",
    "through": [],
    "modules": ["shop.b.B"],
    "decided_by": "architect",
}


@pytest.mark.parametrize(("roots", "expected"), [(["src"], "UNKNOWN"), (["src", "other"], "FAIL")])
def test_another_root_can_contain_the_same_package(
    release_core: Path, tmp_path: Path, roots: list[str], expected: str
) -> None:
    files = {
        "src/orders/Order.java": "package shop.src.orders; public class Order {}",
        "src/stock/Stock.java": "package shop.src.stock; public class Stock {}",
        "other/orders/X.java": (
            "package shop.src.orders;\nimport shop.src.stock.Stock;\npublic class X { Stock s; }"
        ),
    }
    nodes = {"src/orders": node("orders"), "src/stock": node("stock"), "other": node("other")}
    ban = rule(
        "BAN",
        "forbidden_dependency",
        source="shop.src.orders",
        target="shop.src.stock",
        include_type_checking=True,
    )
    scan = f'language = "java"\nroots = {json.dumps(roots)}\nnamespace = "shop.src"\n'
    project(tmp_path, "java", files, rules=[ban], nodes=nodes, scan=scan)
    frame = json.loads(command(release_core, tmp_path, "--json").stdout)["frame"]
    assert frame["rules"]["BAN"][1] == expected
    if expected == "UNKNOWN":
        assert "outside the scan roots" in frame["explained"]["BAN"]


def verdicts(core: Path, root: Path, order: str, *, back: str = "", **a: object) -> dict[str, str]:
    files = {
        "src/a/A.java": f"package shop.a;\n{order}\n",
        "src/b/B.java": f"package shop.b;\n{back}\npublic class B {{ public static int v; }}\n",
    }
    nodes = {"src/a": node("a", **a), "src/b": node("b", modules=["shop.b.B"])}
    project(root, "java", files, rules=RULES, nodes=nodes, scan=SCAN)
    rules = json.loads(command(core, root, "--json").stdout)["frame"]["rules"]
    return {entry["id"]: rules[entry["id"]][1] for entry in RULES}


@pytest.mark.parametrize(
    "order",
    [
        "import shop.b.B;\npublic class A { B b; }",
        "import static shop.b.B.v;\npublic class A {}",
        "public class A { shop.b.B b; }",
    ],
)
def test_a_written_use_without_a_grant_fails(
    release_core: Path, tmp_path: Path, order: str
) -> None:
    assert verdicts(release_core, tmp_path, order) == {
        "SIBLINGS": "FAIL",
        "CYCLES": "UNKNOWN",
        "REQUIRES": "FAIL",
        "INTERFACE": "UNKNOWN",
    }


def test_two_written_uses_make_a_cycle(release_core: Path, tmp_path: Path) -> None:
    order = "import shop.b.B;\npublic class A { B b; }"
    found = verdicts(release_core, tmp_path, order, back="import shop.a.A;")
    assert found["CYCLES"] == "FAIL"


@pytest.mark.parametrize(
    "order",
    [
        "import shop.b.*;\npublic class A { B b; }",
        "public class A { int v = shop.b.B.v; }",
        "import java.util.List;\npublic class A { List<String> l; }",
        "public class A { void broken( }",
        # No gap: the scan proves no closure, so an absent use gives no PASS.
        "public class A {}",
    ],
)
def test_no_written_proof_leaves_each_rule_open(
    release_core: Path, tmp_path: Path, order: str
) -> None:
    assert set(verdicts(release_core, tmp_path, order).values()) == {"UNKNOWN"}


def test_a_granted_use_is_no_violation(release_core: Path, tmp_path: Path) -> None:
    order = "import shop.b.B;\npublic class A { B b; }"
    found = verdicts(release_core, tmp_path, order, requires=[GRANT])
    assert (found["REQUIRES"], found["INTERFACE"]) == ("UNKNOWN", "UNKNOWN")


@pytest.mark.parametrize(
    "order",
    [
        "import shop.b.*;\npublic class A { B b; }",
        "public class A { int v = shop.b.B.v; }",
        "public class A { void broken( }",
        "import java.util.List;\npublic class A {}",
        # No gap: a dependency can need no written name, for example an inherited type.
        "public class A {}",
    ],
)
def test_a_required_use_that_a_gap_can_hide_is_not_missing(
    release_core: Path, tmp_path: Path, order: str
) -> None:
    grant = {**GRANT, "obligation": "required"}
    found = verdicts(release_core, tmp_path, order, requires=[grant])
    assert found["REQUIRES"] == "UNKNOWN"
