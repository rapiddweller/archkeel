# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A code search answers from the Base store while the Code index builds (AD-4463)."""

import sqlite3
from concurrent.futures import ThreadPoolExecutor, wait
from contextlib import ExitStack
from pathlib import Path
from threading import Event

import pytest
from mcp_support import python_project

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.code import impact, operations
from archkeel.explorer.code.operations import open_code_tools
from archkeel.explorer.publish import current_store as identity
from archkeel.explorer.snapshot import store


@pytest.fixture
def release_build(monkeypatch: pytest.MonkeyPatch) -> Event:
    """Hold the background build until a test lets it finish."""
    gate = Event()
    warm = impact._CodeAnalysis._warm

    def held(self: impact._CodeAnalysis) -> None:
        assert gate.wait(timeout=60)
        warm(self)

    monkeypatch.setattr(impact._CodeAnalysis, "_warm", held)
    return gate


def open_project(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    root = tmp_path / "repo"
    python_project(root)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    return root


def test_search_answers_from_base_while_the_index_builds(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, release_build: Event
) -> None:
    root = open_project(tmp_path, monkeypatch)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        early = api.code_search("calculate")
        assert early["index_state"] == "building"
        assert early["gaps"] == ["code_index_building"]
        assert early["freshness_checked_at"]
        assert "snapshot" not in early
        assert [row["path"] for row in early["items"]] == ["src/app/logic.py"]
        # A cursor continues the stored answer, so wait cannot turn it into a complete one.
        cursor = api.code_search("", limit=1)["next_cursor"]
        page = api.code_search("", cursor=cursor, limit=1, wait=True)
        assert page["index_state"] == "building" and "snapshot" not in page
        assert page["gaps"] == ["code_index_building"]
        # Test files are not in Base. A provisional answer must not claim them.
        tests = api.code_search("", file="tests/test_logic.py")
        assert tests["index_state"] == "building" and not tests["items"]
        # A call resolution of Base can be superseded, so a call search waits.
        with ThreadPoolExecutor(max_workers=1) as client:
            calls = client.submit(api.code_search, "calculate", scope="calls")
            assert not wait([calls], timeout=0.2).done
            release_build.set()
            full = calls.result(timeout=60)
        assert "index_state" not in full and full["snapshot"]
        assert any(row["path"] == "tests/test_logic.py" for row in full["items"])
        later = api.code_search("calculate")
        assert "index_state" not in later and later["snapshot"] == full["snapshot"]


def test_a_published_code_index_answers_a_new_connection_at_once(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, release_build: Event
) -> None:
    root = open_project(tmp_path, monkeypatch)
    with ExitStack() as lease:
        first = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        published = first.code_search("", wait=True, limit=1)
        assert first.code_search("", cursor=published["next_cursor"], limit=1)["items"]
    with ExitStack() as lease:
        second = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        found = second.code_search("calculate")
        assert "index_state" not in found and found["snapshot"] == published["snapshot"]


def test_test_search_waits_for_the_complete_index(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = open_project(tmp_path, monkeypatch)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        found = api.code_search("", scope="tests")
        assert "index_state" not in found
        assert {row["path"] for row in found["items"]} == {"tests/test_logic.py"}


def test_a_failed_build_reports_its_error_once(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = open_project(tmp_path, monkeypatch)

    def fail(self: impact._CodeAnalysis) -> None:
        raise ValueError("injected build failure")

    monkeypatch.setattr(impact._CodeAnalysis, "_warm", fail)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        assert api.code_search("calculate")["index_state"] == "building"
        with pytest.raises(ValueError, match="injected build failure"):
            api.code_search("calculate", wait=True)
        assert api.code_search("calculate", wait=True)["snapshot"]


def test_a_source_change_discards_the_pending_build(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, release_build: Event
) -> None:
    root = open_project(tmp_path, monkeypatch)
    now = [100.0]
    monkeypatch.setattr(identity, "_monotonic", lambda: now[0])
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        assert api.code_search("calculate")["index_state"] == "building"
        (root / "src/app/extra.py").write_text("def calculate_more():\n    return 2\n")
        now[0] += 2.1
        changed = api.code_search("calculate_more")
        assert changed["index_state"] == "building" and len(changed["items"]) == 1
        release_build.set()
        full = api.code_search("calculate_more", wait=True)
        assert [row["path"] for row in full["items"]] == ["src/app/extra.py"]


def test_the_provisional_read_holds_the_base_lease(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, release_build: Event
) -> None:
    root = open_project(tmp_path, monkeypatch)
    opened = operations.open_snapshot
    checked: list[Path] = []

    def open_after_eviction_attempt(path: Path):
        # Eviction needs the exclusive lock. It must fail before the reader opens the store.
        with pytest.raises(sqlite3.OperationalError, match="locked"):
            with store._lock(store._lease(path), exclusive=True):
                pass
        checked.append(path)
        return opened(path)

    monkeypatch.setattr(operations, "open_snapshot", open_after_eviction_attempt)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        assert api.code_search("calculate")["index_state"] == "building"
        release_build.set()
    assert len(checked) == 1


def test_obsolete_builds_neither_run_nor_overlap(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = open_project(tmp_path, monkeypatch)
    now = [100.0]
    monkeypatch.setattr(identity, "_monotonic", lambda: now[0])
    gate, second = Event(), Event()
    prepare = impact.prepare_code_index
    entered: list[Path] = []

    def held(project: ProjectRoot, *args, **kwargs):
        entered.append(project.path)
        if len(entered) == 1:
            assert gate.wait(timeout=60)
        else:
            second.set()
        return prepare(project, *args, **kwargs)

    def edit(number: int) -> None:
        (root / "src/app/extra.py").write_text(f"def calculate_more():\n    return {number}\n")
        now[0] += 2.1

    monkeypatch.setattr(impact, "prepare_code_index", held)
    with ExitStack() as lease, ThreadPoolExecutor(max_workers=1) as client:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        api.code_search("calculate")
        # The second build is queued behind the running one. The third replaces it.
        for number in (1, 2):
            edit(number)
            assert api.code_search("calculate_more")["index_state"] == "building"
        edit(3)
        full = client.submit(api.code_search, "calculate_more", wait=True)
        overlapped = second.wait(timeout=1)
        gate.set()
        assert [row["path"] for row in full.result()["items"]] == ["src/app/extra.py"]
        # The running build and the waiting query. Neither queued build ran.
        assert not overlapped and len(entered) == 2


def test_close_waits_for_a_running_build(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, release_build: Event
) -> None:
    root = open_project(tmp_path, monkeypatch)
    lease = ExitStack()
    api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
    assert api.code_search("calculate")["index_state"] == "building"
    with ThreadPoolExecutor(max_workers=1) as client:
        closing = client.submit(lease.close)
        assert not wait([closing], timeout=0.2).done
        release_build.set()
        closing.result(timeout=60)
