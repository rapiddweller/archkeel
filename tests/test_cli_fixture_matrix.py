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

import json
import os
import tomllib
from pathlib import Path

import pytest
from core_support import run
from corpus_support import commit_tree
from rust_repository import repository as rust_repository
from test_cli_native_dart_imports import BASE as DART_BASE
from test_cli_native_dart_imports import project as dart_project
from test_cli_native_python_imports import BASE, RULE, command, project, verdict
from test_collector_false_pass_sources import BASE as TYPESCRIPT_BASE
from test_collector_false_pass_sources import CONTRACT as TYPESCRIPT_CONTRACT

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
        code, envelope = run("report", "--root", str(root))
        text = command(release_core, root, "--text", "--all", verb="report")
    frame = envelope["frame"]
    assert code == text.returncode == 1
    assert frame["rules"][rule][1] == "FAIL"
    assert f"{rule}: FAIL" in text.stdout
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


@pytest.mark.parametrize(
    ("kind", "rule", "source", "expected", "exit_code"),
    [
        (
            "forbidden_dependency",
            {"source": "app.client", "target": "app.service", "include_type_checking": True},
            "import os\n",
            "PASS",
            0,
        ),
        (
            "forbidden_dependency",
            {"source": "app.client", "target": "app.service", "include_type_checking": True},
            "import app.service\n",
            "FAIL",
            1,
        ),
        (
            "forbidden_construct",
            {
                "source": "app.client",
                "constructs": ["any_annotation"],
                "allowed_sources": [],
                "exact_sources": [],
            },
            "def f(x: int): pass\n",
            "PASS",
            0,
        ),
        (
            "forbidden_construct",
            {
                "source": "app.client",
                "constructs": ["any_annotation"],
                "allowed_sources": [],
                "exact_sources": [],
            },
            "from typing import Any\ndef f(x: Any): pass\n",
            "FAIL",
            1,
        ),
    ],
)
def test_python_capability_through_json_and_text_report(
    release_core: Path,
    tmp_path: Path,
    kind: str,
    rule: dict,
    source: str,
    expected: str,
    exit_code: int,
) -> None:
    # AD-2260 rules 1 and 9: a written violation fails; a conforming source passes.
    contract_rule = {**RULE, **rule, "id": "CAPABILITY", "kind": kind}
    root = project(tmp_path, {**BASE, "src/app/client.py": source}, contract_rules=[contract_rule])
    result = command(release_core, root, "--json", verb="report")
    assert result.returncode == exit_code, result.stdout + result.stderr
    envelope = json.loads(result.stdout)
    assert envelope["status"] == expected
    assert envelope["frame"]["rules"]["CAPABILITY"] == [kind, expected]
    text = command(release_core, root, "--text", "--all", verb="report")
    assert text.returncode == exit_code, text.stdout + text.stderr
    assert f"CAPABILITY: {expected}" in text.stdout


@pytest.mark.parametrize(
    ("source", "expected", "exit_code"),
    [
        ("export const a = 1;\n", "PASS", 0),
        ('import "../b/t";\nexport const a = 1;\n', "FAIL", 1),
    ],
)
def test_typescript_forbidden_import_through_json_and_text_report(
    release_core: Path, tmp_path: Path, source: str, expected: str, exit_code: int
) -> None:
    # AD-2260 rule 1: the written import is a door; AD-2390 keeps import-level rules.
    rule = {
        **RULE,
        "provenance": ["README.md"],
        "id": "CAPABILITY",
        "kind": "forbidden_dependency",
        "source": "app.src.a",
        "target": "app.src.b",
        "include_type_checking": True,
    }
    contract = {**TYPESCRIPT_CONTRACT, "rules": [rule]}
    files = {
        **TYPESCRIPT_BASE,
        "architecture-contract.json": json.dumps(contract),
        "src/a/a.ts": source,
    }
    for name, content in files.items():
        path = tmp_path / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")
    commit_tree(tmp_path)
    result = command(release_core, tmp_path, "--json", verb="report")
    assert result.returncode == exit_code, result.stdout + result.stderr
    envelope = json.loads(result.stdout)
    assert envelope["status"] == expected
    assert envelope["frame"]["rules"]["CAPABILITY"] == ["forbidden_dependency", expected]
    text = command(release_core, tmp_path, "--text", "--all", verb="report")
    assert text.returncode == exit_code, text.stdout + text.stderr
    assert f"CAPABILITY: {expected}" in text.stdout


def test_python_boundary_types_is_refused_at_contract_load(
    release_core: Path, tmp_path: Path
) -> None:
    # AD-2260 rule 14: a rule that the Python profile cannot check is refused.
    rule = {**RULE, "id": "TYPES", "kind": "boundary_types", "source": "app.client"}
    root = project(tmp_path, BASE, contract_rules=[rule])
    result = command(release_core, root, "--json", verb="report")
    assert result.returncode == 2, result.stdout + result.stderr
    envelope = json.loads(result.stdout)
    assert envelope["status"] is None
    assert "TYPES" in result.stdout
    assert "refusal" in envelope
    assert "frame" not in envelope


def test_python_missing_import_holds_only_import_rules(release_core: Path, tmp_path: Path) -> None:
    # AD-2260 rule 12: a missing import affects dependency evidence, not file assignment.
    rules = [
        {
            **RULE,
            "id": "FORBID",
            "kind": "forbidden_dependency",
            "source": "app.client",
            "target": "app.service",
            "include_type_checking": True,
        },
        {**RULE, "id": "ASSIGN", "kind": "complete_assignment", "source": "app"},
    ]
    root = project(
        tmp_path, {**BASE, "src/app/client.py": "import app.missing\n"}, contract_rules=rules
    )
    result = command(release_core, root, "--json", verb="report")
    assert result.returncode == 2, result.stdout + result.stderr
    envelope = json.loads(result.stdout)
    assert envelope["status"] == "UNKNOWN"
    assert envelope["frame"]["rules"]["FORBID"] == ["forbidden_dependency", "UNKNOWN"]
    assert envelope["frame"]["rules"]["ASSIGN"] == ["complete_assignment", "PASS"]
    text = command(release_core, root, "--text", "--all", verb="report")
    assert text.returncode == 2, text.stdout + text.stderr
    assert "FORBID: UNKNOWN" in text.stdout
    assert "ASSIGN: PASS" in text.stdout


def test_python_allowed_dependency_is_refused_at_contract_load(
    release_core: Path, tmp_path: Path
) -> None:
    # AD-2260 rules 4 and 14: requires grants an edge; unsupported declarations are refused.
    rules = [
        {
            **RULE,
            "id": "ALLOW",
            "kind": "allowed_dependency",
            "source": "app.client",
            "target": "app.service",
        },
        {**RULE, "id": "REQUIRES", "kind": "complete_requires"},
    ]
    root = project(tmp_path, BASE, contract_rules=rules)
    result = command(release_core, root, "--json", verb="report")
    assert result.returncode == 2, result.stdout + result.stderr
    envelope = json.loads(result.stdout)
    assert envelope["status"] is None
    assert "ALLOW" in result.stdout
    assert "refusal" in envelope
    assert "frame" not in envelope


def test_dart_symbol_uml_is_refused_at_contract_load(
    release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    # AD-2260 rule 14: a symbol-level UML target needs facts that Dart does not provide.
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    code, envelope = run("validate", "--root", str(FIXTURES / "H-uml-dart"))
    assert code == 2
    assert envelope["status"] is None
    assert "refusal" in envelope
    assert "frame" not in envelope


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
    assert envelope["status"] is None
    assert "UNSUPPORTED" in result.stdout
    assert "refusal" in envelope
    assert "frame" not in envelope
