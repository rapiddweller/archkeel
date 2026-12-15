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

from archkeel import explorer_startup
from archkeel.cli import core_explorer_http as http
from archkeel.explorer_map import MapScopePages
from archkeel.explorer_mcp_session import _ActiveSession


@pytest.mark.parametrize("transport", ["studio", "mcp"])
def test_rescan_replaces_both_caches_and_refuses_a_stale_page(
    tmp_path: Path, transport: str
) -> None:
    old, new = tmp_path / "old.sqlite", tmp_path / "new.sqlite"
    state = http._ExplorerState(old, tmp_path) if transport == "studio" else _ActiveSession(old)
    state.set_rescan(lambda: (new, ()), ())
    _, maps, projections = state.current(old.stem)
    state.run_rescan()
    with pytest.raises(ValueError, match="snapshot changed"):
        state.current(old.stem)
    path, next_maps, next_projections = state.current(new.stem)
    assert path == new
    assert next_maps is not maps
    assert next_projections is not projections


def test_rescan_swaps_snapshot_and_layer_cache_together(tmp_path: Path, monkeypatch) -> None:
    old, new = tmp_path / "old.sqlite", tmp_path / "new.sqlite"
    state = http._ExplorerState(old, tmp_path)
    state.set_rescan(lambda: (new, ()), ())
    old_db = sqlite3.connect(":memory:")
    new_db = sqlite3.connect(":memory:")
    for db, layers in ((old_db, ["A", "B"]), (new_db, ["B", "A"])):
        db.execute("CREATE TABLE frame(document TEXT NOT NULL)")
        db.execute(
            "INSERT INTO frame VALUES (?)",
            (json.dumps({"topology": {"layers": [{"part": "shell", "layers": layers}]}}),),
        )
    assert state.current()[1]._layers(old_db)["part:shell"] == ["A", "B"]
    constructing, proceed, reading = Event(), Event(), Event()

    def delayed_cache() -> MapScopePages:
        constructing.set()
        assert proceed.wait(5)
        return MapScopePages()

    monkeypatch.setattr(explorer_startup, "MapScopePages", delayed_cache)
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
        path, pages, _ = read.result(timeout=5)
    assert path == new
    assert pages._layers(new_db)["part:shell"] == ["B", "A"]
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
