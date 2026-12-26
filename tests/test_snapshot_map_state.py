# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A map request must use the cache of its snapshot during a rescan."""

import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from threading import Event

import pytest

from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT
from archkeel.explorer.http import server as http
from archkeel.explorer.mcp.session import _ActiveSession, _rescan_call
from archkeel.explorer.query import startup as explorer_startup
from archkeel.explorer.snapshot.runs import Run


@pytest.mark.parametrize("transport", ["studio", "mcp"])
def test_rescan_replaces_both_caches_and_refuses_a_stale_page(
    tmp_path: Path, transport: str
) -> None:
    old, new = tmp_path / "old.sqlite", tmp_path / "new.sqlite"
    state = http._ExplorerState(old, tmp_path) if transport == "studio" else _ActiveSession(old)
    first, second = Run(old, 1), Run(new, 2)
    state.set_rescan(lambda: (new, (first, second)), (first,))
    before = state.current(old.stem)
    state.run_rescan()
    with pytest.raises(ValueError, match="snapshot changed"):
        state.current(old.stem)
    after = state.current(new.stem)
    assert before.path == old and before.runs == (first,)
    assert after.path == new and after.runs == (first, second)
    assert after.maps is not before.maps
    assert after.cache is not before.cache


def test_rescan_swaps_snapshot_and_layer_cache_together(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, native_schema: str
) -> None:
    old, new = tmp_path / "old.sqlite", tmp_path / "new.sqlite"
    state = http._ExplorerState(old, tmp_path)
    state.set_rescan(lambda: (new, ()), ())
    old_db = sqlite3.connect(":memory:")
    new_db = sqlite3.connect(":memory:")
    for db, layers in ((old_db, ["A", "B"]), (new_db, ["B", "A"])):
        db.executescript(native_schema)
        db.execute(
            "INSERT INTO snapshot_meta"
            "(format_version,layer,artifact_kind,evidence_key,root,complete) "
            "VALUES (?,'base','verification','source',?,1)",
            (CURRENT_STORE_FORMAT, str(tmp_path.resolve())),
        )
        db.execute(
            "INSERT INTO declared_layers(seq,part,layers_json) VALUES (0,'shell',?)",
            (json.dumps(layers),),
        )
    assert state.current().maps._layers(old_db)["part:shell"] == ["A", "B"]
    constructing, proceed, reading = Event(), Event(), Event()

    generation_type = explorer_startup.Generation

    def delayed_generation(path, runs):
        constructing.set()
        assert proceed.wait(5)
        return generation_type(path, runs)

    monkeypatch.setattr(explorer_startup, "Generation", delayed_generation)
    with ThreadPoolExecutor(max_workers=2) as pool:
        swap = pool.submit(http.run_rescan, state)
        assert constructing.wait(5)
        assert http.run_rescan(state) is None

        def read_current():
            reading.set()
            return state.current()

        read = pool.submit(read_current)
        try:
            assert reading.wait(5)
            assert state._lock.locked()
            assert not read.done()
        finally:
            proceed.set()
        assert swap.result(timeout=5) == "new"
        generation = read.result(timeout=5)
    assert generation.path == new
    assert generation.maps._layers(new_db)["part:shell"] == ["B", "A"]
    old_db.close()
    new_db.close()


def test_failed_rescan_releases_locks_and_keeps_snapshot(tmp_path: Path) -> None:
    old, new = tmp_path / "old.sqlite", tmp_path / "new.sqlite"
    state = http._ExplorerState(old, tmp_path)

    def fail():
        raise OSError("publication failed")

    state.set_rescan(fail, ())
    with pytest.raises(OSError, match="publication failed"):
        http.run_rescan(state)
    assert state.snapshot == old
    assert not state.write_lock.locked()
    state.set_rescan(lambda: (new, ()), ())
    assert http.run_rescan(state) == "new"


BUSY = {"outcome": "busy", "authorized": False, "message": "A rescan is already running."}


@pytest.mark.parametrize("transport", ["studio", "mcp"])
@pytest.mark.parametrize("fails", [False, True], ids=["published", "refused"])
def test_one_of_two_parallel_rescans_runs_and_the_turn_is_free_afterwards(
    tmp_path: Path, transport: str, fails: bool
) -> None:
    old, new = tmp_path / "old.sqlite", tmp_path / "new.sqlite"
    studio = transport == "studio"
    state = http._ExplorerState(old, tmp_path) if studio else _ActiveSession(old)
    started, proceed, scans = Event(), Event(), []

    def publish():
        scans.append(1)
        started.set()
        assert proceed.wait(5)
        if fails:
            raise OSError("publication failed")
        return new, ()

    def rescan():
        if not studio:
            return _rescan_call(state, tmp_path, None)
        try:
            return http.run_rescan(state)
        except OSError as error:
            return str(error)

    state.set_rescan(publish, ())
    with ThreadPoolExecutor(max_workers=1) as pool:
        first = pool.submit(rescan)
        try:
            assert started.wait(5)
            assert rescan() == (None if studio else BUSY)
        finally:
            proceed.set()
        answer = first.result(timeout=5)
    assert len(scans) == 1
    if studio:
        assert answer == ("publication failed" if fails else "new")
    else:
        assert answer["message" if fails else "snapshot"] == (
            "publication failed" if fails else "new"
        )
    with state.rescan_turn() as free:
        assert free
    state.set_rescan(lambda: (new, ()), ())
    answer = rescan()
    assert (answer if studio else answer["snapshot"]) == "new"
