# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Each Python writer has a separate window (AD-2471)."""

import hashlib
import json
import subprocess
import sys
from pathlib import Path

import pytest
from core_support import EMPTY_GRAPH
from test_cli_native_python_imports import BASE, RULE, edit_json, project, rows, verdict


def test_write_through_a_local_module_alias_has_its_own_window(
    release_core: Path, tmp_path: Path
) -> None:
    source = (
        "from app import service as pub\n"
        "def secret(): return 42\n"
        "p = pub\n"
        "p.f = secret\n"
        "assert pub.f() == 42\n"
    )
    rules = [{**RULE, "id": "ASSIGN", "kind": "complete_assignment", "source": "app"}]
    graph = EMPTY_GRAPH.replace("flowchart LR\n", "flowchart LR\n    client --> service\n")
    files = {**BASE, "src/app/client.py": source, "p": graph}
    root = project(tmp_path, files, contract_rules=rules)
    subprocess.run([sys.executable, "-c", source], cwd=root / "src", check=True)
    result = verdict(release_core, root)
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL", result
    windows = result["frame"]["windows"]["WINDOWS-ACCEPTED"]
    writers = [window for window in windows if window.get("window_kind") == "python_writer"]
    assert len(writers) == 1, windows
    writer = writers[0]
    assert (writer["file"], writer["line"]) == ("src/app/client/__init__.py", 4)
    assert writer["runtime_site"]["witness"]["python_writer"]["modules"] == []
    [escape] = [window for window in windows if window.get("window_kind") == "python_runtime"]
    _approve(root, escape)
    assert rows(verdict(release_core, root))["WINDOWS-ACCEPTED"] == "FAIL"
    _approve(root, writer)
    result = verdict(release_core, root)
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL", result
    assert result["status"] == "FAIL" and result["exit_code"] == 1


def _writer_evidence(source: str, receiver: str = "service", line: int = 2) -> list[str]:
    statement = source.splitlines()[line - 1]
    columns = [statement.index(receiver), statement.index(receiver, 1)]
    location = f"src/app/client/__init__.py\x1f{line}\x1f{line}\x1f"
    return [
        "EVD-" + hashlib.sha256(f"{location}{column}".encode()).hexdigest()[:16]
        for column in columns
    ]


def test_two_writes_on_one_line_have_distinct_windows(release_core: Path, tmp_path: Path) -> None:
    source = "from app import service\nservice.VALUE = 2; service.OTHER = 3\n"
    root = project(tmp_path, {**BASE, "src/app/client.py": source})
    subprocess.run(
        [sys.executable, "-c", source],
        cwd=root / "src",
        check=True,
    )
    result = verdict(release_core, root)
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL", result
    windows = [
        window
        for window in result["frame"]["windows"]["WINDOWS-ACCEPTED"]
        if "module namespace can change" in window["cause"]
    ]
    assert len(windows) == 2, windows
    assert len({window["id"] for window in windows}) == 2, windows
    locations = result["frame"]["locations"]
    sites = [locations[window["evidence"][0]] for window in windows]
    assert [site["line"] for site in sites] == [2, 2], sites
    assert {window["evidence"][0] for window in windows} == set(_writer_evidence(source))


@pytest.mark.parametrize("reexport", [False, True])
def test_two_identical_writes_are_ambiguous_and_neither_is_approvable(
    release_core: Path, tmp_path: Path, reexport: bool
) -> None:
    """Owner decision 2026-12-08: an approval names ONE operation. Two writes of one item that read
    the same share their anchor: both are reported ambiguous and an approval applies to neither."""
    if reexport:
        source = "from app.facade import app as pub\np = pub\np.VALUE = 2; p.VALUE = 2\n"
        keys = _writer_evidence(source, "p", 3)
    else:
        source = "from app import service\nservice.VALUE = 2; service.VALUE = 2\n"
        keys = _writer_evidence(source)
    files = {
        **BASE,
        "src/app/client.py": source,
        "src/app/facade.py": "import app.service as app\n",
    }
    root = project(tmp_path / "twice", files, contract_rules=[])
    subprocess.run([sys.executable, "-c", source], cwd=root / "src", check=True)
    frame = verdict(release_core, root)["frame"]
    by_evidence = {
        window["evidence"][0]: window
        for window in frame["windows"]["WINDOWS-ACCEPTED"]
        if window.get("window_kind") == "python_writer"
    }
    assert len(by_evidence) == 2
    writer_one, writer_two = (by_evidence[key] for key in keys)
    witness = writer_one["runtime_site"]["witness"]["python_writer"]
    other_witness = writer_two["runtime_site"]["witness"]["python_writer"]
    assert witness["modules"] == ([] if reexport else ["app.service"])
    assert witness["anchor"] == other_witness["anchor"]
    assert witness["statement"] == other_witness["statement"]
    assert writer_one["runtime_site"]["ambiguous"] and writer_two["runtime_site"]["ambiguous"]
    _approve(root, writer_one)

    result = verdict(release_core, root)
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL", result
    windows = {window["id"]: window for window in result["frame"]["windows"]["WINDOWS-ACCEPTED"]}
    for window in (writer_one, writer_two):
        assert windows[window["id"]]["rejected_approvals"][0]["reason"] == "ambiguous_operation"
        assert "approval" not in windows[window["id"]]


@pytest.mark.parametrize("reexport", [False, True])
def test_one_unique_write_is_approvable(release_core: Path, tmp_path: Path, reexport: bool) -> None:
    """The same write, alone in its item, matches its approval (shown untrusted: no human)."""
    if reexport:
        source = "from app.facade import app as pub\np = pub\np.VALUE = 2\n"
    else:
        source = "from app import service\nservice.VALUE = 2\n"
    files = {
        **BASE,
        "src/app/client.py": source,
        "src/app/facade.py": "import app.service as app\n",
    }
    root = project(tmp_path / "once", files, contract_rules=[])
    frame = verdict(release_core, root)["frame"]
    [writer] = [
        window
        for window in frame["windows"]["WINDOWS-ACCEPTED"]
        if window.get("window_kind") == "python_writer"
    ]
    assert not writer["runtime_site"].get("ambiguous")
    _approve(root, writer)
    result = verdict(release_core, root)
    windows = [
        window
        for window in result["frame"]["windows"]["WINDOWS-ACCEPTED"]
        if window.get("window_kind") == "python_writer"
    ]
    [window] = windows
    assert window["rejected_approvals"][0]["reason"] == "human_authorization_missing"
    assert "approval" not in window


def _approve(root: Path, window: dict) -> None:
    site = window["runtime_site"]
    kind = window["window_kind"]
    name = "WRITER" if kind == "python_writer" else "ESCAPE"
    pattern = {
        "id": f"REVIEW-{name}",
        "premise_id": f"P-{name}",
        "window_kind": kind,
        "site": {key: site[key] for key in ("path", "caller", "witness")},
        "decided_by": "architect",
        "authored_by": "agent",
        "approved_by": "fixture reviewer",
        "rationale": "Accept this operation only.",
    }
    encoded = json.dumps(pattern, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    pattern["entry_digest"] = hashlib.sha256(encoded.encode()).hexdigest()
    edit_json(
        root,
        ".archkeel.json",
        lambda contract: (
            contract.setdefault("declarations", {})
            .setdefault("window_patterns", [])
            .append(pattern)
        ),
    )
