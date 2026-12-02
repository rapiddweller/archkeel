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

import contextlib
import io
import json
import os
import subprocess
import tomllib
from pathlib import Path

import pytest
from core_support import run
from corpus_support import commit_tree
from explorer_support import browser, serve
from rust_repository import repository as rust_repository
from test_cli_native_dart_imports import BASE as DART_BASE
from test_cli_native_dart_imports import project as dart_project
from test_cli_native_python_imports import BASE, RULE, command, project, verdict
from test_collector_false_pass_sources import BASE as TYPESCRIPT_BASE
from test_collector_false_pass_sources import CONTRACT as TYPESCRIPT_CONTRACT

from archkeel.cli import core_only
from tools import fixture_source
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


def test_each_supported_rule_and_language_has_a_scenario(release_core: Path) -> None:
    catalog = json.loads(subprocess.check_output([str(release_core), "rules"], text=True))
    supported = {
        (rule["kind"], language)
        for rule in catalog["rules"]
        for language, status in rule["status"].items()
        if status != "refused"
    }
    scenarios = {
        (scenario["kind"], scenario["language"])
        for entry in RUNS
        for scenario in entry.get("scenarios", [])
        if scenario["expected"] != "refused"
    }
    missing = sorted(supported - scenarios)
    assert not missing, f"supported rule and language pairs without a scenario: {missing}"


@pytest.mark.parametrize("entry", RUNS, ids=lambda entry: entry["name"])
def test_fixture_matches_its_product_expectation(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, entry: dict
) -> None:
    if not entry.get("verification", True):
        pytest.skip(entry["verification_reason"])
    assert "intent" in entry, f"{entry['name']} has no product expectation"
    if fixture_source.load(FIXTURES / entry["root"]) and not os.environ.get(
        "ARCHKEEL_FETCH_SOURCES"
    ):
        pytest.skip("the pinned source needs the network")
    if entry.get("facts_unavailable"):
        monkeypatch.delenv("ARCHKEEL_ALLOW_BUILD", raising=False)
        monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "empty-facts"))
    edits = entry.get("plant", {}).get("edits")
    with fixture_tree(FIXTURES / entry["root"], edits, CACHE) as root:
        flags = ["--config", entry["config"]] if entry.get("config") else []
        timeout = 900 if entry["language"] == "rust" else 60
        result = command(
            release_core, root, "--json", *flags, verb=entry["command"], timeout=timeout
        )
        text = command(
            release_core, root, "--text", "--all", *flags, verb=entry["command"], timeout=timeout
        )
        if entry.get("showcase", True):
            page = tmp_path / "report.html"
            html = command(
                release_core,
                root,
                "--json",
                "--output",
                str(page),
                "--format",
                "html",
                *flags,
                verb=entry["command"],
                timeout=timeout,
            )
    expected = entry.get("expect", {})
    exit_code = (
        expected["exit_code"]
        if "exit_code" in expected
        else {"PASS": 0, "CONDITIONAL_PASS": 0, "FAIL": 1, "UNKNOWN": 2}[entry["intent"]]
    )
    assert result.returncode == exit_code, result.stdout + result.stderr
    envelope = json.loads(result.stdout)
    if entry["intent"] == "REFUSED":
        assert envelope["outcome"] == expected.get("outcome", "contract_refused")
        assert expected["refusal_rule"] in json.dumps(envelope["refusal"])
        assert "frame" not in envelope
        assert text.returncode == exit_code, text.stdout + text.stderr
        return
    assert envelope["status"] == entry["intent"]
    if entry.get("showcase", True):
        assert html.returncode == exit_code, html.stdout + html.stderr
        assert page.is_file(), html.stdout + html.stderr
        if entry["intent"] == "CONDITIONAL_PASS":
            with serve(tmp_path) as base, browser(tmp_path / "profile") as viewer:
                viewer.open(f"{base}/report.html")
                assert viewer.evaluate(
                    "ArchkeelFlow.reportScene.atlas.components.every(c => c.status === undefined)"
                )
                assert viewer.evaluate(
                    "ArchkeelFlow.reportScene.atlas.cells.every(c => c.status == null)"
                )
                assert viewer.evaluate(
                    "ArchkeelFlow.reportScene.atlas.levels.every("
                    "level => level.edges.every(edge => edge.status === undefined))"
                )
                assert (
                    viewer.evaluate("ArchkeelFlow.reportScene.atlas.status") == "CONDITIONAL PASS"
                )
                assert viewer.evaluate(
                    "ArchkeelFlow.reportScene.atlas.rule_assessments"
                    ".some(rule => rule.status === 'CONDITIONAL_PASS')"
                )
                rendered = viewer.evaluate("document.body.innerText")
                assert "CONDITIONAL PASS" in rendered
                for premises in expected.get("premises", {}).values():
                    for premise in premises:
                        assert premise in rendered
    frame = envelope["frame"]
    if "gap_reason" in expected:
        assert any(expected["gap_reason"] in gap["reason"] for gap in frame["collection_gaps"]), (
            frame
        )
    for rule, status in expected.get("rules", {}).items():
        assert frame["rules"][rule][1] == status, frame
        assert f"{rule}: {status.replace('_', ' ')}" in text.stdout
    for rule, kind in expected.get("kinds", {}).items():
        assert frame["rules"][rule][0] == kind, frame
    for rule, detail in expected.get("details", {}).items():
        assert any(
            all(row.get(key) == value for key, value in detail.items())
            for row in frame["details"][rule]
        ), frame
    for rule, count in expected.get("detail_count", {}).items():
        assert len(frame["details"][rule]) == count, frame
    for rule, site in expected.get("sites", {}).items():
        assert any(
            frame["locations"][evidence] == site
            for row in frame["details"][rule]
            for evidence in row["evidence"]
        ), frame
    for rule, premises in expected.get("premises", {}).items():
        assert sorted(row["subject"] for row in frame["premises"][rule]) == sorted(premises)
    for rule, site in expected.get("windows", {}).items():
        assert any(
            not window.get("approval")
            and any(frame["locations"][evidence] == site for evidence in window["evidence"])
            for window in frame["windows"][rule]
        ), frame
    assert text.returncode == exit_code, text.stdout + text.stderr


def test_each_refused_rule_and_language_has_a_scenario(release_core: Path) -> None:
    catalog = json.loads(subprocess.check_output([str(release_core), "rules"], text=True))
    refused = {
        (rule["kind"], language)
        for rule in catalog["rules"]
        for language, status in rule["status"].items()
        if status == "refused"
    }
    scenarios = {
        (scenario["kind"], scenario["language"])
        for entry in RUNS
        for scenario in entry.get("scenarios", [])
        if scenario["expected"] == "refused"
    }
    missing = sorted(refused - scenarios)
    assert not missing, f"refused rule and language pairs without a scenario: {missing}"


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


UNIMPLEMENTED = [
    (
        "source_ownership",
        {
            "source": "app",
            "mode": "confined",
            "symbols": ["app.service.VALUE"],
            "owner": "app.service",
            "roles": ["definition", "read"],
        },
    ),
    (
        "bounded_numeric_operand",
        {"source": "app", "form": "both", "terminal_suffix": "nonce", "minimum_value": 8},
    ),
    (
        "catalog_argument",
        {
            "source": "app.client",
            "target": "app.service.read",
            "parameter": "key",
            "catalog": "app.service.Key",
        },
    ),
    ("catalog_use", {"source": "app.client", "catalog": "app.service.Key"}),
    (
        "forbidden_effect_under_condition",
        {
            "source": "app.client",
            "target": "app.service.read",
            "condition": {"kind": "parameter", "owner": "app.client.run", "name": "seeded"},
        },
    ),
]


@pytest.mark.parametrize(("kind", "fields"), UNIMPLEMENTED)
@pytest.mark.parametrize("language", ["python", "typescript", "dart", "rust"])
def test_unimplemented_rule_is_refused_at_contract_load(
    release_core: Path, tmp_path: Path, language: str, kind: str, fields: dict
) -> None:
    # AD-2260 rules 13 and 14: a rule without an evaluator cannot produce a verdict.
    rule = {**RULE, **fields, "id": "UNSUPPORTED", "kind": kind}
    if language == "python":
        root = project(tmp_path, BASE, contract_rules=[rule])
        path = root / "architecture-contract.json"
        contract = json.loads(path.read_text())
    elif language == "typescript":
        root = tmp_path
        rule["provenance"] = ["README.md"]
        contract = {**TYPESCRIPT_CONTRACT, "rules": [rule]}
        for name, content in {
            **TYPESCRIPT_BASE,
            "src/a/a.ts": "export const a = 1;\n",
        }.items():
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content, encoding="utf-8")
        path = root / "architecture-contract.json"
        commit_tree(root)
    elif language == "dart":
        root = dart_project(tmp_path, DART_BASE)
        path = root / "architecture-contract.json"
        contract = json.loads(path.read_text())
        contract["rules"] = [rule]
    else:
        rule["provenance"] = ["docs/target.md"]
        root = rust_repository(tmp_path, release_core, rules=(rule,), type_reach=False)
        path = root / "architecture-contract.json"
        contract = json.loads(path.read_text())
    contract["schema_version"] = "3.26.0"
    path.write_text(json.dumps(contract))
    result = command(release_core, root, "--json", verb="report")
    assert result.returncode == 2, result.stdout + result.stderr
    envelope = json.loads(result.stdout)
    assert envelope["outcome"] == "contract_refused"
    assert "UNSUPPORTED" in result.stdout
    assert "refusal" in envelope
    assert "frame" not in envelope
