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
from contract_projects import PYTHON_DEFAULTS
from core_support import runtime_statuses
from test_cli_core_only_scan import command
from test_cli_core_uml_compare import module, target
from test_cli_native_python_imports import rows, verdict
from test_cli_python_gap_effects import FILES, ON_FILES, RULES, components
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
    root: Path,
    files: dict[str, str],
    records: list[dict[str, Any]],
    premises: list[Any],
    *,
    uml: dict[str, Any] | None = None,
) -> None:
    components(root, {**FILES, **files})
    path = root / ".archkeel.json"
    contract = json.loads(path.read_text())
    contract["declarations"] = {"trojan_horse_reach": records, "premises": premises}
    if uml is not None:
        contract["declarations"]["uml"] = uml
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
        "agent",
        "architect",
        "exec",
        "missing",
        "decided_by",
        "approved_by",
        "authored_by",
        "rationale",
    ],
)
def test_legacy_site_approval_is_refused_and_plain_reach_stays_open(
    release_core: Path, tmp_path: Path, case: str
) -> None:
    path = "src/app/service/model.py"
    source = site(", {}")
    form = "exec" if case == "exec" else "eval"
    if case == "exec":
        source = source.replace("return eval", "exec")
    files = {path: source}
    anchor = RECORD | {"trojan_horse": form, "user_code": False, "loads": [], "scope": "run"}
    found = with_statement(release_core, tmp_path / "anchor", files, anchor)
    entry = RECORD | {
        "trojan_horse": form,
        "scope": found["scope"],
        "statement": found["statement"],
    }
    role = "architect" if case == "architect" else "agent"
    decision = {
        "premise_id": PREMISE["id"],
        "authored_by": role,
        "decided_by": role,
        "approved_by": "Review lead" if role == "agent" else "Project architect",
    }
    premise = dict(PREMISE)
    if case != "missing":
        entry.update(decision, path=path)
        stamp(entry, premise)
    if case in {"decided_by", "approved_by", "authored_by", "rationale"}:
        del entry[case]
        stamp(entry, premise)
    for file, code in files.items():
        compile(code, file, "exec")
    root = tmp_path / "project"
    stated(root, files, [entry], [premise])
    result = json.loads(command(release_core, root, "--json", verb="validate").stdout)
    if case != "missing":
        assert result["exit_code"] == 2
        assert "trojan_horse_reach approvals are retired" in json.dumps(result), result
        return
    frame = result["frame"]
    windows = frame["windows"]["WINDOWS-ACCEPTED"]
    assert not [window for window in windows if "approval" in window]
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
    assert (result["status"], result["exit_code"]) == ("FAIL", 1)


def stamp(entry: dict[str, Any], premise: dict[str, Any]) -> None:
    content = {key: value for key, value in entry.items() if key != "entry_digest"}
    receipt = json.dumps(
        {"entry": content, "premise": premise},
        sort_keys=True,
        separators=(",", ":"),
        ensure_ascii=False,
    )
    entry["entry_digest"] = sha256(receipt.encode()).hexdigest()


@pytest.mark.parametrize("approved", [False, True])
def test_a_passing_uml_target_names_the_window_approval(
    release_core: Path, tmp_path: Path, approved: bool
) -> None:
    path = "src/app/service/model.py"
    source = site(", {}")
    compile(source, path, "exec")
    files = {path: source}
    anchor = RECORD | {"user_code": False, "loads": [], "scope": "run"}
    found = with_statement(release_core, tmp_path / "anchor", files, anchor)
    entry = RECORD | {"scope": found["scope"], "statement": found["statement"]}
    decision = {
        "premise_id": PREMISE["id"],
        "authored_by": "agent",
        "decided_by": "agent",
        "approved_by": "Review lead",
    }
    if approved:
        entry.update(decision, path=path)
        stamp(entry, PREMISE)
    entity = module("model", RECORD["module"], "python") | {"provenance": ["p"]}
    root = tmp_path / "project"
    stated(
        root,
        files,
        [entry],
        [PREMISE],
        uml=target(entities=[entity], relationships=[]),
    )

    result = json.loads(command(release_core, root, "--json", verb="validate").stdout)
    if approved:
        assert result["exit_code"] == 2
        assert "trojan_horse_reach approvals are retired" in json.dumps(result), result
        return
    [uml_row] = [name for name in rows(result) if name.startswith("UML-TARGET-")]
    # AD-2260: the UML target reads its doors (PASS); the open window fails the run.
    assert rows(result)[uml_row] == "PASS"
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
    assert (result["status"], result["exit_code"]) == ("FAIL", 1)
    premises = result["frame"].get("premises", {})
    assert uml_row not in premises


@pytest.mark.parametrize("namespace", [", {}", ", scope"])
def test_a_fresh_or_unknown_namespace_passes_under_the_user_code_premise(
    release_core: Path, tmp_path: Path, namespace: str
) -> None:
    result = scanned(release_core, tmp_path, site(namespace))
    assert_doors_pass_with_open_windows(result)
    # AD-2665: the declared premise has no approved decision, so it stands for nothing: the window
    # stays its own FAIL and the run never passes. The record is valid (not refused).
    assert "assuming" not in result["frame"], result["frame"]["assuming"]
    assert [row["id"] for row in result["frame"]["trojan_horse_reach"]] == ["U-EVAL"]
    assert (result["status"], result["exit_code"]) == ("FAIL", 1)
    assert not any(gap["kind"] == "trojan_horse_reach.invalid" for gap in result["gaps"])
    text = command(release_core, tmp_path, "--text").stdout
    assert "premise user_code_outside_product" not in text, text


@pytest.mark.parametrize("namespace", ["", ", globals()", ", vars()", ", locals()"])
def test_a_shared_or_default_namespace_refuses_the_record(
    release_core: Path, tmp_path: Path, namespace: str
) -> None:
    result = scanned(release_core, tmp_path, site(namespace))
    expected = {rule["id"]: "PASS" if rule["id"] in ON_FILES else "FAIL" for rule in RULES}
    expected["FIXED-RUNTIME-LOAD"] = "PASS"
    expected["WINDOWS-ACCEPTED"] = "FAIL"
    expected.update(dict.fromkeys(PYTHON_DEFAULTS, "FAIL"))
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
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"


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
    # AD-2665: the unapproved premise is not applied; the window fails the run.
    assert "assuming" not in result["frame"]
    assert (result["status"], result["exit_code"]) == ("FAIL", 1)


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
    expected = {rule["id"]: "PASS" if rule["id"] in ON_FILES else "FAIL" for rule in RULES}
    expected["FIXED-RUNTIME-LOAD"] = "PASS"
    expected["WINDOWS-ACCEPTED"] = "FAIL"
    expected.update(dict.fromkeys(PYTHON_DEFAULTS, "FAIL"))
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
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
    assert any(g["kind"] == "trojan_horse_reach.invalid" for g in result["gaps"]), result["gaps"]
