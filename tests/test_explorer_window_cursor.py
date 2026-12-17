# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A window cursor belongs to one snapshot and one filter (#2735)."""

import shutil
from collections.abc import Iterator
from pathlib import Path

import pytest
from test_explorer_verdict import ENTITIES, EVAL_LINE, Scan, _scan, _text

from archkeel.explorer.query.dispatch import query


@pytest.fixture(scope="module")
def dynamic(release_core: Path, tmp_path_factory: pytest.TempPathFactory) -> Iterator[Scan]:
    files = {ENTITIES: _text(ENTITIES) + EVAL_LINE}
    with _scan(release_core, tmp_path_factory.mktemp("cache"), files) as scan:
        yield scan


def test_a_window_cursor_is_bound_to_its_snapshot_and_filter(
    dynamic: Scan, tmp_path: Path
) -> None:  # #2735
    first = dynamic.ask("windows", limit=1)
    cursor = first["next_cursor"]
    assert first["total"] == 2 and isinstance(cursor, str)
    second = dynamic.ask("windows", limit=1, cursor=cursor)
    assert second["next_cursor"] is None
    assert second["items"] != first["items"]
    with pytest.raises(ValueError, match="windows cursor"):
        dynamic.ask("windows", limit=1, cursor=cursor, component="model")
    other = tmp_path / "rescanned.sqlite"
    shutil.copyfile(dynamic.snapshot, other)
    with pytest.raises(ValueError, match="windows cursor"):
        query(other, dynamic.root, "windows", {"limit": 1, "cursor": cursor})
    forged = f"{cursor.partition(':')[0]}:99"
    for bad in ('["R","UNKNOWN-1"]', forged, "0000000000000000:1", ":1", cursor + "x"):
        with pytest.raises(ValueError, match="windows cursor"):
            dynamic.ask("windows", limit=1, cursor=bad)
