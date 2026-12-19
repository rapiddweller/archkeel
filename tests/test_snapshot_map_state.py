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
from archkeel.explorer.mcp.session import _ActiveSession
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
