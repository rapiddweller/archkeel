# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The verdict states its test-source scope (#2738). One oversized MCP row is refused (#2737)."""

import sqlite3
from dataclasses import replace
from pathlib import Path
from typing import Any

import pytest
from store_fixture import populate, publish_snapshot
from test_explorer_verdict import _rows, _synthetic

from archkeel.explorer.code import operations
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.records.pages import ANSWER_BYTES
from archkeel.explorer.snapshot.store import SnapshotIdentity, cache_path


def test_the_scope_names_some_excluded_test_sources(tmp_path: Path) -> None:
    answer = _synthetic(tmp_path, replace(_rows(tmp_path), excluded=("t/test_a.py",))).ask(
        "verdict"
    )
    assert answer["excluded_sources"] == 1 and answer["excluded_paths"] == ["t/test_a.py"]
    assert answer["scope"] == "The verification snapshot excludes these test sources."


def test_the_scope_makes_no_exclusion_claim_for_zero_sources(tmp_path: Path) -> None:
    answer = _synthetic(tmp_path, _rows(tmp_path)).ask("verdict")
    assert answer["excluded_sources"] == 0 and answer["excluded_paths"] == []
    assert answer["excluded_paths_cut"] is False
    assert answer["scope"] == "The verification snapshot excludes no test sources."


def test_the_scope_says_when_the_policy_is_unavailable(tmp_path: Path) -> None:
    identity = SnapshotIdentity("revision", "contract", "source")
    path = cache_path(tmp_path / "cache", tmp_path, identity)

    def build(db: sqlite3.Connection) -> None:
        populate(
            db,
            {"version": 1, "components": [], "modules": [], "edges": []},
            tmp_path,
            _rows(tmp_path),
        )
        db.execute("DROP TABLE excluded")

    publish_snapshot(path, identity, build, "UNKNOWN")
    answer = query(path, tmp_path, "verdict", {})
    assert answer["excluded_sources"] is None and "excluded_paths" not in answer
    assert answer["scope"].startswith("This snapshot does not record")


def _tools(monkeypatch: pytest.MonkeyPatch) -> Any:
    monkeypatch.setattr(operations, "open_code_index", lambda *args: object())
    return operations._CodeTools(None, Path(), False, None, None, None)  # type: ignore[arg-type]


def test_one_row_larger_than_the_mcp_limit_is_refused(monkeypatch: pytest.MonkeyPatch) -> None:
    tools = _tools(monkeypatch)
    big = [{"row": "x" * (ANSWER_BYTES + 1)}]
    with pytest.raises(ValueError, match="exceeds the MCP byte limit"):
        tools._page(("a",), lambda: {"items": big}, "", 10)


def test_smaller_rows_page_with_a_cursor(monkeypatch: pytest.MonkeyPatch) -> None:
    tools = _tools(monkeypatch)
    rows = [{"row": f"{n}-" + "x" * (ANSWER_BYTES // 3)} for n in range(4)]
    seen: list[object] = []
    cursor = ""
    for _ in range(len(rows)):
        page = tools._page(("a",), lambda: {"items": list(rows)}, cursor, 10)
        seen += page["items"]
        assert page["total_returned_by_scan"] == 4
        cursor = page["next_cursor"] or ""
        if not cursor:
            break
    assert seen == rows and page["next_cursor"] is None and len(seen) > len(page["items"])
