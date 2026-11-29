# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#2239, AD-1680: a user-code site under the premise `user_code_outside_product`.

Runs through the release core. Consumer: a CI job of a data generator that evaluates user text
by design. The contract states the site and the premise. A fresh or unknown namespace stands and
the PASS names the premise `user_code_outside_product`. A shared or default namespace, and a
module that changes the import system, refuse the record (not applied).
"""

from __future__ import annotations

import json
import subprocess
from hashlib import sha256
from pathlib import Path
from typing import Any

import pytest
from core_support import runtime_statuses
from test_cli_core_only_scan import command
from test_cli_native_python_imports import project, rows, verdict
from test_cli_python_gap_effects import FILES, ON_FILES, RULES
from test_cli_python_trojan_horse_reach import (
    GIT,
    assert_doors_pass_with_open_windows,
    with_statement,
)

PREMISE = {
    "id": "P-USER",
    "name": "user_code_outside_product",
    "rationale": "The expression text is user input.",
    "provenance": ["p"],
}
RECORD = {
    "id": "U-EVAL",
    "module": "app.service.model",
    "trojan_horse": "eval",
    "line": 2,
    "changes": [],
    "user_code": True,
    "rationale": "The text is user input.",
    "provenance": ["p"],
}


def stated(
    root: Path, files: dict[str, str], records: list[dict[str, Any]], premises: list[Any]
) -> None:
    project(root, {**FILES, **files}, contract_rules=RULES)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.23.0"
    contract["declarations"] = {"trojan_horse_reach": records, "premises": premises}
    path.write_text(json.dumps(contract))
    subprocess.run(["git", "-C", str(root), "commit", "-qam", "user"], check=True, env=GIT)


def scanned(binary: Path, root: Path, source: str, *, line: int = 2) -> dict[str, Any]:
    stated(root, {"src/app/service/model.py": source}, [{**RECORD, "line": line}], [PREMISE])
    return verdict(binary, root)


def site(namespace: str) -> str:
    return f"def run(text, scope):\n    return eval(text{namespace})\n"


@pytest.mark.parametrize(
    "case",
    [
        "approved",
        "missing",
        "self",
        "stale",
        "widened",
        "duplicate",
        "duplicate-entry",
        "contradicted",
        "open",
        "pin",
        "kind",
    ],
)
def test_only_exact_independent_approval_closes_a_window(
    release_core: Path, tmp_path: Path, case: str
) -> None:
    path = "src/app/service/model.py"
    source = site(", {}")
    files = {path: source}
    if case == "open":
        files[path] += "\ndef load(name):\n    return __import__(name)\n"
    other_path = "src/app/service/other.py"
    if case == "contradicted":
        files[other_path] = source
    compile(files[path], path, "exec")
    anchor = RECORD | {"user_code": False, "loads": [], "scope": "run"}
    found = with_statement(release_core, tmp_path / "anchor", files, anchor, version="3.23.0")
    entry = RECORD | {"scope": found["scope"], "statement": found["statement"]}
    entries = [entry]
    if case == "contradicted":
        entries.append(entry | {"id": "U-OTHER", "module": "app.service.other"})
    root = tmp_path / "project"
    stated(root, files, entries, [PREMISE])
    waiting = verdict(release_core, root)
    acceptance = "WINDOWS-ACCEPTED"
    [candidate] = [
        w
        for w in waiting["frame"]["windows"][acceptance]
        if w.get("approval", {}).get("path") == path
    ]
    assert candidate["action"].startswith("Entry not approved")
    assert waiting["exit_code"] == 2
    approval = {"site": candidate["approval"], "pr": 1, "author": 1, "reviewer": 2}
    if case == "self":
        approval["reviewer"] = approval["author"]
    if case == "stale":
        approval["site"] = approval["site"] | {"entry_digest": "0" * 64}
    if case == "kind":
        approval["site"] = approval["site"] | {"kind": "exec"}
    if case in {"widened", "duplicate-entry"}:
        contract_path = root / "architecture-contract.json"
        contract = json.loads(contract_path.read_text())
        changed = contract["declarations"]["trojan_horse_reach"]
        if case == "widened":
            del changed[0]["scope"]
        else:
            changed.append(entry | {"id": "U-REPEATED"})
        contract_path.write_text(json.dumps(contract))
        commit(root)
    if case == "contradicted":
        source = "import sys\nsys.modules['unrelated'] = sys\n" + source
        (root / path).write_text(source)
        commit(root)
        current = verdict(release_core, root)["frame"]["windows"][acceptance]
        [other] = [w["approval"] for w in current if "approval" in w]
        assert other["path"] == other_path
        approval["site"] = approval["site"] | {
            "commit": other["commit"],
            "source_digest": other["source_digest"],
        }
    approvals = tmp_path / "approvals.json"
    records = [approval, approval] if case == "duplicate" else [approval]
    data = json.dumps({"approvals": records}).encode()
    approvals.write_bytes(data)
    digest = "0" * 64 if case == "pin" else sha256(data).hexdigest()
    args = ("--window-approvals", str(approvals), "--window-approvals-sha256", digest)
    result = verdict(release_core, root, "validate", *(args if case != "missing" else ()))
    frame = result["frame"]
    closed = {w["premise_id"] for w in frame["windows"][acceptance] if "premise_id" in w}
    if case in {"approved", "open"}:
        assert closed == {entry["id"]}, frame["windows"]
        assert frame["premises"]["CLIENT-NO-SECRET"] == [
            {"kind": "approved_window", "subject": entry["id"]}
        ]
    else:
        assert not closed
    if case == "approved":
        assert rows(result)[acceptance] == "PASS"
        assert (result["status"], result["exit_code"]) == ("PASS", 0)
        assert frame["premises"][acceptance] == frame["premises"]["CLIENT-NO-SECRET"]
        text = command(release_core, root, "--text", *args).stdout
        assert "WINDOWS-ACCEPTED: PASS under assumption U-EVAL" in text
        assert "CLIENT-NO-SECRET: PASS under assumption U-EVAL" in text
    else:
        assert rows(result)[acceptance] == "UNKNOWN"
        assert (result["status"], result["exit_code"]) == ("UNKNOWN", 2)
    if case == "contradicted":
        assert any("import system" in gap["reason"] for gap in result["gaps"])
    if case == "widened":
        assert not any("approval" in window for window in frame["windows"][acceptance])
    if case == "duplicate-entry":
        assert any(gap["kind"] == "trojan_horse_reach.repeated" for gap in result["gaps"])


def commit(root: Path) -> None:
    subprocess.run(["git", "-C", str(root), "commit", "-qam", "change input"], check=True, env=GIT)


@pytest.mark.parametrize("namespace", [", {}", ", scope"])
def test_a_fresh_or_unknown_namespace_passes_under_the_user_code_premise(
    release_core: Path, tmp_path: Path, namespace: str
) -> None:
    result = scanned(release_core, tmp_path, site(namespace))
    assert_doors_pass_with_open_windows(result)
    assuming = result["frame"]["assuming"]
    assert assuming == "premise user_code_outside_product (user-code site U-EVAL)", assuming
    assert not any(gap["kind"] == "trojan_horse_reach.invalid" for gap in result["gaps"])
    text = command(release_core, tmp_path, "--text").stdout
    assert "premise user_code_outside_product (user-code site U-EVAL)" in text, text
    assert "declared reach" not in text, text


@pytest.mark.parametrize("namespace", ["", ", globals()", ", vars()", ", locals()"])
def test_a_shared_or_default_namespace_refuses_the_record(
    release_core: Path, tmp_path: Path, namespace: str
) -> None:
    result = scanned(release_core, tmp_path, site(namespace))
    expected = {rule["id"]: "PASS" if rule["id"] in ON_FILES else "UNKNOWN" for rule in RULES}
    expected["FIXED-RUNTIME-LOAD"] = "PASS"
    expected["WINDOWS-ACCEPTED"] = "UNKNOWN"
    assert runtime_statuses(result) == expected, result
    (gap,) = [g for g in result["gaps"] if g["kind"] == "trojan_horse_reach.invalid"]
    assert "not applied" in gap["reason"] and "user_code_outside_product" in gap["reason"], gap


def test_a_module_that_changes_the_import_system_refuses_the_record(
    release_core: Path, tmp_path: Path
) -> None:
    source = "import sys\nsys.modules['x'] = sys\n" + site(", {}")
    result = scanned(release_core, tmp_path, source, line=4)
    gaps = [g for g in result["gaps"] if g["kind"] == "trojan_horse_reach.invalid"]
    assert gaps and "import system" in gaps[0]["reason"], result["gaps"]
    assert not result["frame"].get("trojan_horse_reach")
    assert rows(result)["WINDOWS-ACCEPTED"] == "UNKNOWN"


# Counter-probes of the design (#2239): the site lives in a module that no rule path reaches.
OTHER = {"src/app/service/other.py": site(", {}")}
OTHER_RECORD = {**RECORD, "module": "app.service.other"}


def test_a_rule_between_modules_that_do_not_reach_the_site_still_reads_the_premise(
    release_core: Path, tmp_path: Path
) -> None:
    # Counter-probe 1: user code could poison `sys.modules` for any module, so no PASS is plain.
    stated(tmp_path, OTHER, [OTHER_RECORD], [PREMISE])
    result = verdict(release_core, tmp_path)
    assert_doors_pass_with_open_windows(result)
    assert result["frame"]["assuming"] == (
        "premise user_code_outside_product (user-code site U-EVAL)"
    )
    # The rules that read no code stay plain.
    assert set(result["frame"]["premises"]) == {r["id"] for r in RULES} - set(ON_FILES)


def test_a_real_forbidden_edge_stays_a_fail_beside_a_user_code_record(
    release_core: Path, tmp_path: Path
) -> None:
    files = {**OTHER, "src/app/client/page.py": "import app.service.secret\n"}
    stated(tmp_path, files, [OTHER_RECORD], [PREMISE])
    done = command(release_core, tmp_path, "--json", verb="validate")
    result = json.loads(done.stdout)
    assert rows(result)["CLIENT-NO-SECRET"] == "FAIL", result
    assert done.returncode == 1


def test_a_premise_without_a_record_changes_nothing(release_core: Path, tmp_path: Path) -> None:
    # Counter-probe 3: no record, so the site keeps holding every graph rule.
    stated(tmp_path, OTHER, [], [PREMISE])
    result = verdict(release_core, tmp_path)
    expected = {rule["id"]: "PASS" if rule["id"] in ON_FILES else "UNKNOWN" for rule in RULES}
    expected["FIXED-RUNTIME-LOAD"] = "PASS"
    expected["WINDOWS-ACCEPTED"] = "UNKNOWN"
    assert runtime_statuses(result) == expected, result
    assert "assuming" not in result["frame"]


def test_a_record_that_names_loads_is_refused_by_the_contract(
    release_core: Path, tmp_path: Path
) -> None:
    # Counter-probe 5: the record supplies no declared import, so user code adds no product edge.
    stated(tmp_path, OTHER, [{**OTHER_RECORD, "loads": ["app.service.secret"]}], [PREMISE])
    done = command(release_core, tmp_path, "--json", verb="validate")
    assert "cannot name loads" in done.stdout + done.stderr, done.stdout[:600]
    assert done.returncode != 0


@pytest.mark.parametrize("namespace", [", sys.modules", ", app.__dict__"])
def test_a_product_namespace_refuses_the_record(
    release_core: Path, tmp_path: Path, namespace: str
) -> None:
    # Counter-probe 4: the namespace is the product's own, so the premise is contradicted.
    source = "import sys, app\n" + site(namespace)
    result = scanned(release_core, tmp_path, source, line=3)
    assert not result["frame"].get("trojan_horse_reach")
    assert rows(result)["WINDOWS-ACCEPTED"] == "UNKNOWN"
    assert any(g["kind"] == "trojan_horse_reach.invalid" for g in result["gaps"]), result["gaps"]
