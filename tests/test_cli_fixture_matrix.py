# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Each project of `fixtures/` runs through the release core and meets its stated intent.

The matrix states what a scenario is for (`intent`: a planted violation FAILs, a clean demo PASSes,
a sound hold stays UNKNOWN) and which issue blocks it when the core differs (`blocked_by`). It holds
no observed count, scope text or gap list: the gallery shows those (AD-462, AD-1261). Never weaken
an intent to make this test pass.
"""

from __future__ import annotations

import os
import tomllib
from pathlib import Path

import pytest
from core_support import run
from test_cli_native_python_imports import verdict

from archkeel.cli import core_only
from tools.fixture_tree import fixture_tree
from tools.report_gallery import MATRIX, load_runs

FIXTURES = MATRIX.parent
RUNS = load_runs()
CACHE = Path(os.environ["ARCHKEEL_SOURCE_CACHE"]) if "ARCHKEEL_SOURCE_CACHE" in os.environ else None


def _scan(run_entry: dict) -> dict:
    return tomllib.loads((FIXTURES / run_entry["root"] / _config(run_entry)).read_text())["scan"]


def _config(run_entry: dict) -> str:
    return run_entry.get("config") or "archkeel.toml"


def test_run_names_are_unique_and_safe_as_directory_names() -> None:
    names = [run["name"] for run in RUNS]
    assert len(names) == len(set(names))
    assert all(name.replace("-", "").replace("_", "").isalnum() for name in names)


@pytest.mark.parametrize("entry", RUNS, ids=lambda entry: entry["name"])
def test_language_and_contract_follow_the_project_config(entry: dict) -> None:
    scan = _scan(entry)
    assert entry["language"] == scan.get("language", "python")
    assert entry["contract"] == [scan["contract"]]
    assert all((FIXTURES / entry["root"] / path).is_file() for path in entry["contract"])


def test_shop_repository_owns_the_package_entry_point(release_core: Path) -> None:
    rule = "store:STORE-REQUIRES-COMPLETE"
    shop = FIXTURES / "F-architecture"
    assert verdict(release_core, shop)["frame"]["rules"][rule][1] == "PASS"
    edit = {"path": "shop/store/__init__.py", "append": "\nfrom shop.store.sqlite import vacuum\n"}
    with fixture_tree(shop, [edit]) as root:
        frame = verdict(release_core, root)["frame"]
    assert frame["rules"][rule][1] == "FAIL"
    [finding] = frame["details"][rule]
    assert (finding["source"], finding["target"]) == ("shop.store", "shop.store.sqlite")


@pytest.mark.parametrize(
    ("name", "rule", "target", "cause"),
    [
        (
            "M-plant-interface",
            "INTERFACE-BOUNDARY",
            "orders.pricing.tax:Vat",
            "missing provider publication",
        ),
        (
            "M-plant-requires",
            "REQUIRES-COMPLETE",
            "orders.storage",
            "undeclared component dependency",
        ),
    ],
)
def test_review_demo_identifies_the_forbidden_import(
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    name: str,
    rule: str,
    target: str,
    cause: str,
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    entry = next(run for run in RUNS if run["name"] == name)
    with fixture_tree(FIXTURES / entry["root"], entry["plant"]["edits"], CACHE) as root:
        _, envelope = run("report", "--root", str(root))
    frame = envelope["frame"]
    assert frame["rules"][rule][1] == "FAIL"
    [detail] = frame["details"][rule]
    assert (detail["source"], detail["target"], detail["cause"]) == ("orders.api", target, cause)
    assert any(
        frame["locations"][evidence]["path"] == "orders/api.py"
        and frame["locations"][evidence]["line"] == 8
        for evidence in detail["evidence"]
    )


def test_the_scope_line_counts_the_gaps_that_the_report_lists(
    release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """AD-644: the scope line and `holds` read the one class of each gap; the numbers agree.

    Truth of the fixture: three files that the collector cannot analyse leave the whole scope
    unknown; the loader call states its effect (`every_module`, AD-634).
    """
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    _, envelope = run("report", "--root", str(FIXTURES / "golden-python" / "synthetic-gaps"))
    frame = envelope["frame"]
    reported = frame["explain"]["holds"]["gaps_total"]
    kinds = [gap["kind"] for gap in frame["collection_gaps"]]
    assert reported == len(kinds), kinds
    whole = kinds.count("exception_gap")
    assert frame["scope"] == (
        f"incomplete scope: the collector reports {reported} coverage gaps; "
        f"{whole} of them leave the whole scope unknown"
    )
