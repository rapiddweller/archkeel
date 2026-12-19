# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The verdict states its test-source scope (#2738). One oversized MCP row is refused (#2737)."""

import json
import sqlite3
from dataclasses import replace
from pathlib import Path
from typing import Any

import pytest
from test_explorer_verdict import Scan, _rows, _synthetic

from archkeel.explorer.code import operations
from archkeel.explorer.records.pages import ANSWER_BYTES


def test_the_scope_names_some_excluded_test_sources(tmp_path: Path, native_schema: str) -> None:
    answer = _synthetic(
        tmp_path, replace(_rows(tmp_path), excluded=("t/test_a.py",)), native_schema=native_schema
    ).ask("verdict")
    assert answer["excluded_sources"] == 1 and answer["excluded_paths"] == ["t/test_a.py"]
    assert answer["scope"] == "The verification snapshot excludes these test sources."


def test_the_scope_makes_no_exclusion_claim_for_zero_sources(
    tmp_path: Path, native_schema: str
) -> None:
    answer = _synthetic(tmp_path, _rows(tmp_path), native_schema=native_schema).ask("verdict")
    assert answer["excluded_sources"] == 0 and answer["excluded_paths"] == []
    assert answer["excluded_paths_cut"] is False
    assert answer["scope"] == "The verification snapshot excludes no test sources."


def test_the_scope_says_when_the_policy_is_unavailable(tmp_path: Path, native_schema: str) -> None:
    scan = _synthetic(tmp_path, _rows(tmp_path), native_schema=native_schema)
    with sqlite3.connect(scan.snapshot) as db:
        db.execute("DROP TABLE excluded")
    answer = scan.ask("verdict")
    assert answer["excluded_sources"] is None and "excluded_paths" not in answer
    assert answer["scope"].startswith("This snapshot does not record")


def test_missing_input_records_do_not_claim_freshness(tmp_path: Path, native_schema: str) -> None:
    rows = replace(_rows(tmp_path), status="PASS", exit_code=0, sources={})
    scan = _synthetic(tmp_path, rows, native_schema=native_schema)
    with sqlite3.connect(scan.snapshot) as db:
        db.execute("DROP TABLE source")
    answer = Scan(tmp_path, scan.snapshot).ask("verdict")
    assert (answer["status"], answer["exit_code"], answer["freshness"]) == ("PASS", 0, "unknown")
    assert answer["changed_inputs"] == []
    assert "identity is not available" in answer["freshness_reason"]
    assert "Run a new scan" in answer["action"]


def test_a_path_that_two_parts_exclude_is_stored_once(tmp_path: Path, native_schema: str) -> None:
    rows = replace(_rows(tmp_path), excluded=("t/test_a.py", "t/test_a.py", "t/test_b.py"))
    answer = _synthetic(tmp_path, rows, native_schema=native_schema).ask("verdict")
    assert answer["excluded_sources"] == 2
    assert answer["excluded_paths"] == ["t/test_a.py", "t/test_b.py"]


def test_the_excluded_paths_keep_the_answer_bound(tmp_path: Path, native_schema: str) -> None:
    paths = tuple(f"src/{n}/" + "目录/" * 90 + "test_file.py" for n in range(25))
    answer = _synthetic(
        tmp_path, replace(_rows(tmp_path), excluded=paths), native_schema=native_schema
    ).ask("verdict")
    assert len(json.dumps(answer, ensure_ascii=False).encode()) < 16 * 1024
    assert answer["excluded_sources"] == len(paths) and answer["excluded_paths_cut"] is True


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
