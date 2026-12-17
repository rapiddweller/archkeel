# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A damaged Core publication must not reach a CLI consumer."""

import json

import pytest
from test_cli_core_only_boundary import _response
from test_explorer_verification_view_browser import _clean_project

from archkeel.cli import core_only
from archkeel.exchange import scan as scan_request


@pytest.mark.parametrize(
    "damage, message",
    [
        ("ASSIGNMENT", "ASSIGNMENT"),
        ("FIXED-RUNTIME-LOAD", "FIXED-RUNTIME-LOAD"),
        ("total", "evaluated_rules_count"),
        ("empty", "coverage"),
        ("projection", "coverage"),
        ("part", "coverage"),
        ("root", "coverage"),
        ("complete", "WINDOWS-ACCEPTED"),
        ("count", "WINDOWS-ACCEPTED"),
        ("missing", "WINDOWS-ACCEPTED"),
        ("windows", "verification.windows"),
    ],
)
def test_changed_scan(release_core, tmp_path, monkeypatch, capsys, damage, message):
    root = _clean_project(tmp_path / "project")
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    argv = ["validate", "--root", str(root), "--json"]
    assert core_only.run(argv) == 0
    document = json.loads(capsys.readouterr().out)["frame"]
    result = document["verification"]
    if damage in document["rules"]:
        document["rules"].pop(damage)
        row = next(row for row in result["rules"] if row["id"] == damage)
        result["rules"].remove(row)
        result["counts"]["PASS"] -= 1
        result["evaluated_rules_count"] -= 1
        result[
            "declared_rules_count" if row["origin"] == "declared" else "builtin_checks_count"
        ] -= 1
    elif damage == "total":
        result["evaluated_rules_count"] += 1
    elif damage == "empty":
        document["coverage"] = result["coverage"] = []
    elif damage == "projection":
        result["coverage"] = []
    elif damage == "part":
        document["self_test"]["parts"] = [
            dict(part="other", collect=document["self_test"]["collect"])
        ]
    elif damage == "root":
        document["coverage"][0]["roots"] = ["other/**"]
    elif damage == "missing":
        document["window_inventory"] = document["windows"] = {}
    elif damage == "windows":
        result["windows"] = [{"rule": "WINDOWS-ACCEPTED", "id": "unreported", "open": True}]
    else:
        document["window_inventory"]["WINDOWS-ACCEPTED"][damage] = 1 if damage == "count" else False
    monkeypatch.setattr(scan_request, "exchange", lambda *a, **kw: (_response(document), 0))
    assert core_only.run(argv) == 2
    refusal = json.loads(capsys.readouterr().out)["refusal"]
    assert refusal["kind"] == "core_error" and message in refusal["message"]
