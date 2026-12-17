# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A qualified TypeScript contract type names one compiler binding."""

import json
from pathlib import Path

import pytest
from contract_projects import project, rule
from contract_tree import node
from core_support import run

from archkeel.cli import core_only

ORDER = "export interface Order { id: string }\n"


@pytest.mark.parametrize(
    ("source", "expected", "cause"),
    [
        ("./sales/index", "PASS", None),
        ("./billing/index", "FAIL", None),
        ("generic", "UNKNOWN", "generic_parameter"),
        ("merged", "UNKNOWN", "shop.Order: the binding names several definitions"),
        ("sales", "UNKNOWN", "external type definition is outside"),
        ("billing", "FAIL", None),
        ("absent", "UNKNOWN", "type identity not proven"),
    ],
)
def test_qualified_order_uses_the_compiler_definition(
    release_core: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    source: str,
    expected: str,
    cause: str | None,
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    files = {}
    if source in {"sales", "billing", "absent"}:
        order = {"kind": "external", "name": "Order", "reference": "sales:Order"}
        for package in ("sales", "billing"):
            files[f"node_modules/{package}/package.json"] = json.dumps(
                {"name": package, "types": "index.d.ts"}
            )
            files[f"node_modules/{package}/index.d.ts"] = ORDER
    else:
        order = {
            "kind": "record",
            "name": "Order",
            "binding": "app.src.provider.sales.index_x2e_ts:Order",
            "fields": [{"name": "id", "type": "text"}],
        }
        files["src/provider/sales/index.ts"] = ORDER
        files["src/provider/billing/index.ts"] = ORDER
        if source == "merged":
            files["src/provider/sales/index.ts"] += ORDER
            source = "./sales/index"
    files["src/provider/api.ts"] = (
        "export function read<Order>(value: Order): Order[] { return [value]; }"
        if source == "generic"
        else f'import type {{ Order as Item }} from "{source}";\n'
        "export function read(value: Item): Item[] { return [value]; }"
    )
    operation = {
        "name": "read",
        "binding": "app.src.provider.api_x2e_ts:read",
        "signature": {
            "parameters": [{"name": "value", "type": "shop.Order"}],
            "returns": {"list": "shop.Order"},
        },
    }
    shop = node("shop", provides=[{"id": "api", "operations": [operation]}], types=[order])
    root = project(
        tmp_path / "project",
        "typescript",
        files,
        rules=[rule("SIG", "signature_conformity")],
        nodes={"src/provider": shop},
    )
    _, result = run("validate", "--root", str(root))
    frame = result["frame"]
    assert frame["rules"]["SIG"][1] == expected, frame
    if cause:
        assert any(cause in row["reason"] for row in frame["rule_holds"]["SIG"]), frame
    if source == "sales":
        assert len(frame["rule_holds"]["SIG"]) == 1
    if expected == "FAIL":
        assert [row["source"] for row in frame["details"]["SIG"]] == ["shop.api.read"] * 2
