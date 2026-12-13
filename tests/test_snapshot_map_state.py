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

from archkeel.cli import core_explorer_http as http
from archkeel.explorer_map import MapScopePages


def test_rescan_swaps_snapshot_and_layer_cache_together(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setattr(http, "_ROUTES", {})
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
    assert state.map_current()[1]._layers(old_db)["part:shell"] == ["A", "B"]
    constructing, proceed, reading = Event(), Event(), Event()

    def delayed_cache() -> MapScopePages:
        constructing.set()
        assert proceed.wait(5)
        return MapScopePages()

    monkeypatch.setattr(http, "MapScopePages", delayed_cache)
    with ThreadPoolExecutor(max_workers=2) as pool:
        swap = pool.submit(http.run_rescan, state)
        assert constructing.wait(5)
        assert http.run_rescan(state) is None

        def read_current():
            reading.set()
            return state.map_current()

        read = pool.submit(read_current)
        try:
            assert reading.wait(5)
            assert state._snapshot_lock.locked()
            assert not read.done()
        finally:
            proceed.set()
        assert swap.result(timeout=5) == "new"
        path, pages = read.result(timeout=5)
    assert path == new
    assert pages._layers(new_db)["part:shell"] == ["B", "A"]
    old_db.close()
    new_db.close()


def test_failed_rescan_releases_locks_and_keeps_snapshot(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setattr(http, "_ROUTES", {})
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
