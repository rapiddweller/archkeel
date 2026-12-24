# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A definition search answers early while the code index builds (AD-4463)."""

import json
import os
import sqlite3
import time
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor, wait
from contextlib import ExitStack
from pathlib import Path
from threading import Event

import pytest
from mcp_support import python_project

from archkeel.exchange import native_scan
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.code import impact, operations
from archkeel.explorer.code.operations import open_code_tools
from archkeel.explorer.publish import current_store as identity
from archkeel.explorer.publish.store_timings import scan_timings
from archkeel.explorer.snapshot import store


@pytest.fixture
def release_build(monkeypatch: pytest.MonkeyPatch) -> Event:
    """Hold the background build until a test lets it finish."""
    gate = Event()
    publish = impact._CodeAnalysis._publish_ahead

    def held(self: impact._CodeAnalysis) -> None:
        assert gate.wait(timeout=60)
        publish(self)

    monkeypatch.setattr(impact._CodeAnalysis, "_publish_ahead", held)
    return gate


def open_project(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    root = tmp_path / "repo"
    python_project(root)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    return root


def code_scans(monkeypatch: pytest.MonkeyPatch) -> list[bytes]:
    """Record the request of each `scan --store` call that collects the code layer."""
    scans: list[bytes] = []
    real = identity.exchange

    def spy(binary: str, kind: str, request: bytes, *args: object, **kwargs: object):
        if kind == "scan" and json.loads(request)["code_index"]:
            scans.append(request)
        return real(binary, kind, request, *args, **kwargs)

    monkeypatch.setattr(identity, "exchange", spy)
    return scans


def until(check: Callable[[], bool]) -> None:
    deadline = time.monotonic() + 60
    while not check():
        assert time.monotonic() < deadline
        time.sleep(0.05)


def test_a_definition_search_answers_early_while_the_index_builds(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, release_build: Event
) -> None:
    root = open_project(tmp_path, monkeypatch)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        early = api.code_search("calculate")
        assert early["index_state"] == "building"
        assert early["gaps"] == ["code_index_building"]
        assert early["freshness_checked_at"]
        assert "snapshot" not in early and early["total_returned_by_scan"] is None
        assert [row["path"] for row in early["items"]] == ["src/app/logic.py"]
        assert api.index_state() == {"state": "building", "error": None}
        # A cursor continues the stored answer, so "complete" cannot turn it into a complete one.
        first = api.code_search("", limit=1)
        assert first["total_returned_by_scan"] is None and first["next_cursor"]
        page = api.code_search("", cursor=first["next_cursor"], limit=1, answer="complete")
        assert page["index_state"] == "building" and "snapshot" not in page
        assert page["total_returned_by_scan"] is None
        # A call resolution can still change with the code index, so a call search waits.
        with ThreadPoolExecutor(max_workers=1) as client:
            calls = client.submit(api.code_search, "calculate", scope="calls")
            assert not wait([calls], timeout=0.2).done
            release_build.set()
            full = calls.result(timeout=60)
        assert full["snapshot"]
        assert any(row["path"] == "tests/test_logic.py" for row in full["items"])
        later = api.code_search("calculate")
        assert later["index_state"] == "complete" and later["snapshot"] == full["snapshot"]
        assert later["total_returned_by_scan"] == len(later["items"])
        assert api.index_state() == {"state": "complete", "error": None}


def test_a_name_only_in_a_test_file_is_found_by_a_first_answer(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, release_build: Event
) -> None:
    root = open_project(tmp_path, monkeypatch)
    with ExitStack() as lease, ThreadPoolExecutor(max_workers=1) as client:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        # The early store has no test files: no hit there must not answer "does not exist".
        search = client.submit(api.code_search, "test_unrelated")
        assert not wait([search], timeout=0.2).done
        release_build.set()
        found = search.result(timeout=60)
    assert found["index_state"] == "complete" and found["snapshot"]
    assert [row["path"] for row in found["items"]] == ["tests/test_logic.py"]


def test_a_search_after_an_edit_answers_early_and_starts_one_code_scan(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, release_build: Event
) -> None:
    root = open_project(tmp_path, monkeypatch)
    now = [100.0]
    monkeypatch.setattr(identity, "_monotonic", lambda: now[0])
    scans = code_scans(monkeypatch)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        release_build.set()
        assert api.code_search("calculate", answer="complete")["index_state"] == "complete"
        release_build.clear()
        scans.clear()
        (root / "src/app/extra.py").write_text("def calculate_more():\n    return 2\n")
        now[0] += 2.1
        changed = api.code_search("calculate")
        assert changed["index_state"] == "building" and "snapshot" not in changed
        assert {row["path"] for row in changed["items"]} == {"src/app/logic.py", "src/app/extra.py"}
        # The call search waits for the running background build and does not scan again.
        with ThreadPoolExecutor(max_workers=1) as client:
            calls = client.submit(api.code_search, "calculate_more", scope="calls")
            assert not wait([calls], timeout=0.2).done
            release_build.set()
            assert calls.result(timeout=60)["snapshot"]
        assert len(scans) == 1


def test_the_background_build_stays_the_last_store_selection(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, release_build: Event
) -> None:
    root = open_project(tmp_path, monkeypatch)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        assert api.code_search("calculate")["index_state"] == "building"
        release_build.set()
        # The waiting query reads the published index and opens no selection of its own.
        assert api.code_search("calculate", scope="calls")["snapshot"]
        last = scan_timings(root)["last"]
        assert last is not None and last["outcome"] == "finished"
        assert last["startup_check_seconds"] and last["code_scan_seconds"]
        assert {sample["layer"] for sample in last["samples"]} >= {"identity", "code"}


def settled(api: operations._CodeTools, root: Path) -> bool:
    """The wait of the bench: no store selection runs and no code index builds."""
    return scan_timings(root)["running"] is None and api.index_state()["state"] != "building"


def test_the_build_state_covers_the_start_and_the_end_of_its_selection(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = open_project(tmp_path, monkeypatch)
    gate, seen = Event(), []
    publish = impact._CodeAnalysis._publish_ahead

    def held(self: impact._CodeAnalysis) -> None:
        # Before its store selection opens, and after it closes.
        assert gate.wait(timeout=60)
        publish(self)
        seen.append((scan_timings(root)["last"], api.index_state()["state"]))

    monkeypatch.setattr(impact._CodeAnalysis, "_publish_ahead", held)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        assert api.code_search("calculate")["index_state"] == "building"
        timings = scan_timings(root)
        # The old wait (running is None) ends here, with the early read as last.
        assert timings["running"] is None and timings["last"] is not None
        assert timings["last"]["code_scan_seconds"] is None
        assert not settled(api, root)
        gate.set()
        until(lambda: settled(api, root))
        ((last, state),) = seen
        assert state == "building" and last is not None and last["code_scan_seconds"]
        assert scan_timings(root)["last"] == last


def test_the_wait_ends_after_a_failed_and_after_a_dropped_build(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, release_build: Event
) -> None:
    root = open_project(tmp_path, monkeypatch)
    now = [100.0]
    monkeypatch.setattr(identity, "_monotonic", lambda: now[0])
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        api.code_search("calculate")
        # Two edits: the second build is queued, the third drops it.
        for number in (1, 2):
            (root / "src/app/extra.py").write_text(f"def calculate_more():\n    return {number}\n")
            now[0] += 2.1
            assert api.code_search("calculate_more")["index_state"] == "building"
            assert not settled(api, root)
        release_build.set()
        until(lambda: settled(api, root))
        assert api.index_state() == {"state": "complete", "error": None}

    def fail(self: impact._CodeAnalysis) -> None:
        raise ValueError("injected build failure")

    monkeypatch.setattr(impact._CodeAnalysis, "_publish_ahead", fail)
    (root / "src/app/extra.py").write_text("def calculate_more():\n    return 3\n")
    now[0] += 2.1
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        assert api.code_search("calculate")["index_state"] == "building"
        until(lambda: settled(api, root))
        assert api.index_state()["state"] == "failed"


def test_a_waiting_query_keeps_the_build_state_until_the_worker_is_idle(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, release_build: Event
) -> None:
    root = open_project(tmp_path, monkeypatch)
    with ExitStack() as lease, ThreadPoolExecutor(max_workers=1) as client:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        assert api.code_search("calculate")["index_state"] == "building"
        full = client.submit(api.code_search, "calculate", answer="complete")
        # The waiting query takes the pending build; the worker still waits for its selection.
        until(lambda: api.index._build._pending is None)
        assert not settled(api, root)
        release_build.set()
        assert full.result()["index_state"] == "complete"
        assert settled(api, root)


def test_a_published_code_index_answers_a_new_connection_at_once(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, release_build: Event
) -> None:
    root = open_project(tmp_path, monkeypatch)
    with ExitStack() as lease:
        first = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        published = first.code_search("", answer="complete", limit=1)
        assert first.code_search("", cursor=published["next_cursor"], limit=1)["items"]
    with ExitStack() as lease:
        second = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        found = second.code_search("calculate")
        assert found["index_state"] == "complete" and found["snapshot"] == published["snapshot"]


def test_a_test_search_waits_for_the_complete_index(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = open_project(tmp_path, monkeypatch)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        # A first answer with scope "tests" waits; its state is complete.
        found = api.code_search("", scope="tests", answer="first")
        assert found["index_state"] == "complete"
        assert {row["path"] for row in found["items"]} == {"tests/test_logic.py"}


def test_a_failed_build_stays_visible_until_a_waiting_query_builds(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = open_project(tmp_path, monkeypatch)

    def fail(self: impact._CodeAnalysis) -> None:
        raise ValueError("injected build failure")

    monkeypatch.setattr(impact._CodeAnalysis, "_publish_ahead", fail)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        assert api.code_search("calculate")["index_state"] == "building"
        until(lambda: api.index_state()["state"] == "failed")
        assert api.index_state() == {"state": "failed", "error": "injected build failure"}
        # The next answers show the failure; no new background build starts.
        for _ in range(2):
            failed = api.code_search("calculate")
            assert failed["index_state"] == "failed" and "snapshot" not in failed
            assert failed["gaps"] == ["code_index_failed"]
            assert failed["index_error"] == "injected build failure"
        # A waiting query builds the index itself.
        assert api.code_search("calculate", answer="complete")["snapshot"]
        assert api.index_state() == {"state": "complete", "error": None}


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
        full = api.code_search("calculate_more", answer="complete")
        assert [row["path"] for row in full["items"]] == ["src/app/extra.py"]


def test_the_early_read_holds_the_store_lease(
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
        full = client.submit(api.code_search, "calculate_more", answer="complete")
        overlapped = second.wait(timeout=1)
        gate.set()
        assert [row["path"] for row in full.result()["items"]] == ["src/app/extra.py"]
        # The running build and the waiting query. Neither queued build ran.
        assert not overlapped and len(entered) == 2


def test_close_stops_the_background_build_and_its_core_process(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = open_project(tmp_path, monkeypatch)
    pid_file = tmp_path / "core.pid"
    slow = tmp_path / "slow-core"
    slow.write_text(f'#!/bin/sh\necho $$ > "{pid_file}"\nexec sleep 60\n')
    slow.chmod(0o755)

    def run_slow_core(self: impact._CodeAnalysis) -> None:
        native_scan.exchange(str(slow), "scan", b"{}")

    monkeypatch.setattr(impact._CodeAnalysis, "_publish_ahead", run_slow_core)
    lease = ExitStack()
    api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
    assert api.code_search("calculate")["index_state"] == "building"
    until(lambda: pid_file.is_file() and pid_file.read_text().strip() != "")
    pid = int(pid_file.read_text())
    started = time.monotonic()
    lease.close()
    assert time.monotonic() - started < 10
    with pytest.raises(ProcessLookupError):
        os.kill(pid, 0)
    # A stopped build is no failure of the inputs, and the wait of the bench ends.
    assert api.index_state()["state"] not in {"failed", "building"}
