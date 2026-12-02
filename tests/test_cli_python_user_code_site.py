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
from test_cli_core_uml_compare import ROW as UML_ROW
from test_cli_core_uml_compare import module, target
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
    root: Path,
    files: dict[str, str],
    records: list[dict[str, Any]],
    premises: list[Any],
    *,
    version: str = "3.23.0",
    uml: dict[str, Any] | None = None,
) -> None:
    project(root, {**FILES, **files}, contract_rules=RULES)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = version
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
        "entry-content",
        "premise-content",
        "premise-id",
        "statement",
        "scope",
        "path",
        "kind",
        "widened",
        "duplicate-entry",
        "duplicate-site",
        "contradicted",
        "shared",
        "annotation",
        "open",
        "history",
    ],
)
def test_only_a_current_contract_approval_closes_a_window(
    release_core: Path, tmp_path: Path, case: str
) -> None:
    path = "src/app/service/model.py"
    source = site(", {}")
    form = "exec" if case == "exec" else "eval"
    if case == "exec":
        source = source.replace("return eval", "exec")
    if case == "duplicate-site":
        source = source.replace("return eval", "eval")
    if case == "shared":
        source = site(", globals()")
    if case == "annotation":
        source = (
            "def run(text, scope):\n"
            "    from typing import get_type_hints\n"
            "    return get_type_hints(text)\n"
        )
    files = {path: source}
    if case == "open":
        files[path] += "\ndef load(name):\n    return __import__(name)\n"
    anchor = RECORD | {"trojan_horse": form, "user_code": False, "loads": [], "scope": "run"}
    found = with_statement(release_core, tmp_path / "anchor", files, anchor, version="3.23.0")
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
    if case == "entry-content":
        entry["rationale"] = "A different policy for user text."
    if case == "premise-content":
        premise["rationale"] = "A changed premise."
    if case == "premise-id":
        premise["id"] = "P-REPLACEMENT"
    if case == "statement":
        files[path] = source.replace("eval(text", "eval(text.strip()")
    if case == "scope":
        files[path] = source.replace("def run(", "def run_other(")
    if case == "kind":
        files[path] = source.replace("return eval", "exec")
    if case == "path":
        files["src/app/service/moved.py"] = files.pop(path)
    if case == "widened":
        del entry["scope"]
        stamp(entry, premise)
    entries = [entry]
    if case == "duplicate-entry":
        repeated = entry | {"id": "U-REPEATED"}
        stamp(repeated, premise)
        entries.append(repeated)
    if case == "duplicate-site":
        files[path] += source.splitlines(keepends=True)[1]
    if case == "contradicted":
        files[path] = "import sys\nsys.modules['unrelated'] = sys\n" + source
    for file, code in files.items():
        compile(code, file, "exec")
    root = tmp_path / "project"
    stated(root, files, entries, [premise], version="3.24.0")
    if case == "history":
        assert verdict(release_core, root)["exit_code"] == 0
        contract_path = root / "architecture-contract.json"
        contract = json.loads(contract_path.read_text())
        contract["rules"][0]["rationale"] = "Keep the module layout visible."
        contract_path.write_text(json.dumps(contract, indent=2, sort_keys=True))
        subprocess.run(["git", "-C", str(root), "commit", "-qam", "unrelated"], check=True, env=GIT)
        assert verdict(release_core, root)["exit_code"] == 0
        # A squash-equivalent commit keeps the tree and drops the previous commit IDs.
        squash = subprocess.check_output(
            ["git", "-C", str(root), "commit-tree", "HEAD^{tree}", "-m", "squash"],
            text=True,
            env=GIT,
        ).strip()
        subprocess.run(["git", "-C", str(root), "switch", "--detach", squash], check=True, env=GIT)
    acceptance = "WINDOWS-ACCEPTED"
    result = verdict(release_core, root)
    if case == "rationale":
        assert result["exit_code"] == 2
        assert any(
            "trojan_horse_reach[0] fields mismatch" in gap["reason"] for gap in result["gaps"]
        )
        return
    frame = result["frame"]
    windows = frame["windows"][acceptance]
    closed = [w["approval"] for w in windows if "approval" in w]
    passes = case in {"agent", "architect", "exec", "history"}
    if passes or case == "open":
        assert closed == [decision], windows
        assert frame["premises"]["CLIENT-NO-SECRET"] == [
            {"kind": "approved_window", "subject": premise["id"], "approval": decision}
        ]
    else:
        assert not closed
    if passes:
        # An approved window is a named premise: the rows that read it are CONDITIONAL PASS.
        assert rows(result)[acceptance] == "CONDITIONAL_PASS"
        assert rows(result)["CLIENT-NO-SECRET"] == "CONDITIONAL_PASS"
        assert (result["status"], result["exit_code"]) == ("CONDITIONAL_PASS", 0)
        assert frame["premises"][acceptance] == frame["premises"]["CLIENT-NO-SECRET"]
        text = command(release_core, root, "--text").stdout
        words = f"CONDITIONAL PASS under assumption P-USER (decided_by: {role})"
        assert "WINDOWS-ACCEPTED: CONDITIONAL PASS under premise P-USER" in text
        assert f"CLIENT-NO-SECRET: {words}" in text
        assert f"authored_by: {role}; approved_by: {decision['approved_by']}" in text
    else:
        assert rows(result)[acceptance] == "FAIL"
        assert (result["status"], result["exit_code"]) == ("FAIL", 1)
    if case == "contradicted":
        assert any("import system" in gap["reason"] for gap in result["gaps"])
    if case in {
        "entry-content",
        "premise-content",
        "premise-id",
        "statement",
        "scope",
        "path",
        "kind",
    }:
        assert any(window["action"].startswith("Entry stale") for window in windows), windows
    if case == "duplicate-entry":
        assert any(gap["kind"] == "trojan_horse_reach.repeated" for gap in result["gaps"])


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
    found = with_statement(release_core, tmp_path / "anchor", files, anchor, version="3.23.0")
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
        version="3.24.0",
        uml=target(entities=[entity], relationships=[]),
    )

    result = verdict(release_core, root)
    assert rows(result)[UML_ROW] == ("CONDITIONAL_PASS" if approved else "UNKNOWN")
    premises = result["frame"].get("premises", {})
    if approved:
        assert premises[UML_ROW] == [
            {"kind": "approved_window", "subject": PREMISE["id"], "approval": decision}
        ]
        text = command(release_core, root, "--text", "--all").stdout
        assert f"{UML_ROW}: CONDITIONAL PASS under assumption P-USER (decided_by: agent)" in text
    else:
        assert UML_ROW not in premises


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
    expected = {rule["id"]: "PASS" if rule["id"] in ON_FILES else "FAIL" for rule in RULES}
    expected["FIXED-RUNTIME-LOAD"] = "PASS"
    expected["WINDOWS-ACCEPTED"] = "FAIL"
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
    expected = {rule["id"]: "PASS" if rule["id"] in ON_FILES else "FAIL" for rule in RULES}
    expected["FIXED-RUNTIME-LOAD"] = "PASS"
    expected["WINDOWS-ACCEPTED"] = "FAIL"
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
