# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check early written calls, target not checked, and the complete callers answer."""

import json
from concurrent.futures import ThreadPoolExecutor, wait
from contextlib import ExitStack
from pathlib import Path

import pytest
import test_mcp_provisional_search as provisional
from test_mcp_provisional_search import Gate, open_project

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.code.operations import open_code_tools
from archkeel.explorer.source import call_evidence
from archkeel.git.repository import prepare_disposable_git

release_build = provisional.release_build

_METHOD_CALLS = """\
class Left:
    def run(self):
        return 1


class Right:
    def run(self):
        return 2


def use(left: Left, right: Right):
    return left.run() + right.run()
"""


def test_written_calls_answer_early_and_the_complete_answer_replaces_them(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, release_build: Gate
) -> None:
    root = open_project(tmp_path, monkeypatch)
    with ExitStack() as lease, ThreadPoolExecutor(max_workers=1) as client:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        try:
            early = client.submit(api.code_search, "calculate", scope="calls").result(timeout=10)
            assert early["index_state"] == "building"
            assert "snapshot" not in early and early["total_returned_by_scan"] is None
            assert early["truncated"] is None
            assert early["note"] == (
                "These are written calls, target not checked. "
                "More can follow when the code index is ready, also calls in tests. "
                'Search again with answer="complete" for the checked callers.'
            )
            (row,) = early["items"]
            assert row["path"] == "src/app/logic.py" and row["line"] == 6
            assert row["reference"] and row["callee"] is None and row["resolution"] is None
            assert row["reason"] == "Target not checked."
            pending = client.submit(api.code_search, "calculate", scope="calls", answer="complete")
            assert not wait([pending], timeout=0.2).done
        finally:
            release_build.set()
        full = pending.result(timeout=60)
        assert full["index_state"] == "complete" and full["snapshot"]
        assert {row["path"] for row in full["items"]} == {"src/app/logic.py", "tests/test_logic.py"}
        (resolved,) = [row for row in full["items"] if row["path"] == "src/app/logic.py"]
        assert resolved["callee"] and resolved["resolution"]
        later = api.code_search("calculate", scope="calls")
        assert later["index_state"] == "complete" and later["items"] == full["items"]


@pytest.mark.parametrize(
    ("name", "paths"), [("helper", ["tests/test_logic.py"]), ("not_in_the_project", [])]
)
def test_a_project_store_miss_waits_for_the_complete_answer(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    release_build: Gate,
    name: str,
    paths: list[str],
) -> None:
    root = open_project(tmp_path, monkeypatch)
    with ExitStack() as lease, ThreadPoolExecutor(max_workers=1) as client:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        pending = client.submit(api.code_search, name, scope="calls")
        try:
            assert not wait([pending], timeout=0.2).done
        finally:
            release_build.set()
        found = pending.result(timeout=60)
    assert found["index_state"] == "complete" and found["snapshot"]
    assert [row["path"] for row in found["items"]] == paths
    assert "no callers" not in json.dumps(found).lower()


def test_an_edit_replaces_written_call_rows_before_the_next_code_build(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, release_build: Gate
) -> None:
    root = open_project(tmp_path, monkeypatch)
    before_path = root / "src/app/logic.py"
    with ExitStack() as lease, ThreadPoolExecutor(max_workers=1) as client:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        try:
            before = client.submit(api.code_search, "calculate", scope="calls").result(timeout=10)
            assert before["index_state"] == "building"
            assert [row["path"] for row in before["items"]] == ["src/app/logic.py"]
            before_path.write_text("def calculate():\n    return 2\n")
            (root / "src/app/new_place.py").write_text(
                "from app.logic import calculate\n\n\ndef new_place():\n    return calculate()\n"
            )
            after = client.submit(api.code_search, "calculate", scope="calls").result(timeout=10)
            assert after["index_state"] == "building"
            assert [row["path"] for row in after["items"]] == ["src/app/new_place.py"]
            assert after["freshness_checked_at"] != before["freshness_checked_at"]
        finally:
            release_build.set()


@pytest.mark.parametrize("cap", [1, 1000])
def test_same_method_name_returns_each_written_site_and_keeps_a_known_limit(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    release_build: Gate,
    cap: int,
) -> None:
    root = open_project(tmp_path, monkeypatch)
    (root / "src/app/logic.py").write_text(_METHOD_CALLS)
    monkeypatch.setattr(call_evidence, "_SEARCH_LIMIT", cap)
    with ExitStack() as lease, ThreadPoolExecutor(max_workers=1) as client:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        try:
            early = client.submit(
                api.code_search, "run", scope="calls", file="src/app/logic.py"
            ).result(timeout=10)
        finally:
            release_build.set()
    assert early["index_state"] == "building"
    assert early["truncated"] is (True if cap == 1 else None)
    assert early["total_returned_by_scan"] is None
    assert len(early["items"]) == min(cap, 2)
    if cap == 1:
        assert early["items"][0]["expression"] in {"left.run", "right.run"}
    else:
        assert {row["expression"] for row in early["items"]} == {"left.run", "right.run"}
    for row in early["items"]:
        assert row["callee"] is None and row["resolution"] is None
        assert row["reason"] == "Target not checked."


def test_a_language_with_no_base_call_rows_waits(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, release_build: Gate
) -> None:
    root = tmp_path / "repo"
    root.mkdir()
    (root / "src").mkdir()
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage="kotlin"\nroots=["src"]\nnamespace="app"\n'
    )
    (root / "src/Main.kt").write_text("package app\nfun target() = 1\nfun caller() = target()\n")
    prepare_disposable_git(root)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    with ExitStack() as lease, ThreadPoolExecutor(max_workers=1) as client:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        pending = client.submit(api.code_search, "target", scope="calls")
        try:
            assert not wait([pending], timeout=0.2).done
        finally:
            release_build.set()
        full = pending.result(timeout=60)
    assert full["index_state"] == "complete" and full["snapshot"]
    (row,) = full["items"]
    assert row["expression"] == "target" and row["path"] == "src/Main.kt"
