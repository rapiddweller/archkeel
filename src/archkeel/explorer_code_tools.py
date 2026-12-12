# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bounded code analysis operations for a live Explorer connection."""

from __future__ import annotations

import hashlib
import json
from collections.abc import Callable
from contextlib import ExitStack
from enum import StrEnum
from pathlib import Path
from threading import Lock

from .cli.core_binding import ProjectRoot
from .cli.impact_git import ImpactMode
from .explorer.snapshot.store import open_snapshot
from .explorer_call_paths import inventory, paths
from .explorer_impact import open_code_index
from .explorer_queries import query
from .explorer_records import _records
from .explorer_source import Row
from .explorer_verdict import _ANSWER_BYTES

_INBOUND = "in"
_DIRECTIONS = (_INBOUND, "out")


class SearchScope(StrEnum):
    """The indexed record types that code_search accepts."""

    DEFINITIONS = "definitions"
    TESTS = "tests"
    CALLS = "calls"


def open_code_tools(
    project: ProjectRoot, binary: Path, system: bool, dependency: Path | None, lease: ExitStack
) -> _CodeTools:
    """Keep the live index and page state private to one connection."""
    return _CodeTools(project, binary, system, dependency, lease)


class _CodeTools:
    """Keep the last analysis for paging without replacing the active verification run."""

    def __init__(
        self,
        project: ProjectRoot,
        binary: Path,
        system: bool,
        dependency: Path | None,
        lease: ExitStack,
    ) -> None:
        self.index = open_code_index(project, binary, system, dependency, lease)
        self._lock = Lock()
        self._key = ""
        self._args: tuple[object, ...] = ()
        self._result: Row = {}
        self._items: list[Row] = []

    def _page(
        self, args: tuple[object, ...], run: Callable[[], Row], cursor: str, limit: int
    ) -> Row:
        if not 1 <= limit <= 100:
            raise ValueError("limit must be between 1 and 100")
        with self._lock:
            offset = 0
            if not cursor:
                answer = run()
                rows = list(_records(answer.pop("items")))
                # Staged sources can stay identical while their original paths change.
                digest = hashlib.sha256(json.dumps([args, answer]).encode())
                for row in rows:
                    digest.update(json.dumps(row).encode())
                self._key = digest.hexdigest()
                self._args = args
                self._result = answer
                self._items = rows
            else:
                token, sep, position = cursor.partition(":")
                if not (
                    sep
                    and token == self._key
                    and args == self._args
                    and position.isascii()
                    and position.isdecimal()
                    and len(position) <= 8
                    and 0 < int(position) < len(self._items)
                ):
                    raise ValueError("analysis or arguments changed; restart from the first page")
                offset = int(position)
            items = self._items[offset : offset + limit]
            while True:
                end = offset + len(items)
                more = end < len(self._items)
                page = self._result | {
                    "analysis": self._key,
                    "items": items,
                    "returned": len(items),
                    "total_returned_by_scan": len(self._items),
                    "next_cursor": f"{self._key}:{end}" if more else None,
                    "untrusted": True,
                }
                if len(json.dumps(page).encode()) <= _ANSWER_BYTES:
                    return page
                if len(items) <= 1:
                    raise ValueError("analysis row exceeds the MCP byte limit; reduce depth")
                items.pop()

    def code_search(
        self,
        text: str,
        cursor: str = "",
        limit: int = 25,
        file: str = "",
        scope: SearchScope = SearchScope.DEFINITIONS,
    ) -> Row:
        """Find definitions, tests or written calls. Use file for an exact relative path.

        Use empty text and a file for an outline in line order. A matching call
        expression alone does not establish a target. Check resolution and reason.
        """
        scope = SearchScope(scope)

        def search() -> Row:
            path = self.index.current()
            with open_snapshot(path) as db:
                if scope == SearchScope.CALLS:
                    rows = db.execute(
                        "SELECT id,json_extract(body,'$.expression') AS expression,kind,"
                        "source AS caller,target AS callee,"
                        "json_extract(body,'$.resolution') AS resolution,"
                        "json_extract(body,'$.reason') AS reason,"
                        "json_extract(body,'$.evidence[0].reference') AS reference,"
                        "json_extract(body,'$.evidence[0].path') AS path,"
                        "json_extract(body,'$.evidence[0].line') AS line,"
                        "json_extract(body,'$.part') AS part FROM relation WHERE kind='call' "
                        "AND instr(lower(expression),lower(?))>0 "
                        "AND (?='' OR path=?) ORDER BY path,line,id LIMIT 1001",
                        (text, file, file),
                    ).fetchall()
                else:
                    rows = db.execute(
                        "SELECT id,name,kind,json_extract(body,'$.source') AS reference,"
                        "json_extract(body,'$.is_test') AS is_test,"
                        "json_extract(body,'$.part') AS part,"
                        "json_extract(body,'$.declaration_evidence[0].path') AS path,"
                        "json_extract(body,'$.declaration_evidence[0].line') AS line,"
                        "coalesce(json_extract(body,'$.body_end_line'),"
                        "json_extract(body,'$.declaration_evidence[0].end_line')) AS end_line "
                        "FROM element WHERE json_type(body,'$.declaration_evidence')='array' "
                        "AND instr(lower(name),lower(?))>0 AND (?='' OR path=?) "
                        "AND (?=0 OR is_test=1) ORDER BY path,line,id LIMIT 1001",
                        (text, file, file, scope == SearchScope.TESTS),
                    ).fetchall()
                items: list[Row] = [dict(row) for row in rows[:1000]]
                for item in items:
                    if item.get("is_test") is not None:
                        item["is_test"] = bool(item["is_test"])
                gaps: set[str] = set()
                coverage = inventory(db, gaps)
                return {
                    "snapshot": path.stem,
                    "items": items,
                    "truncated": len(rows) > 1000,
                    "coverage": coverage,
                    "gaps": sorted(gaps),
                }

        return self._page(("code_search", text, file, scope), search, cursor, limit)

    def code_source(
        self, snapshot: str, reference: str, limit: int = 20, start: int | None = None
    ) -> Row:
        """Read a hash-checked excerpt using a reference from code_search or call_paths."""
        with self._lock:
            path = self.index.current()
            if snapshot != path.stem:
                raise ValueError("code snapshot changed; search again")
            args: Row = {"reference": reference, "limit": limit}
            if start is not None:
                args["start"] = start
            result = query(path, self.index.project.path, "source", args)
            if len(json.dumps(result).encode()) > _ANSWER_BYTES:
                raise ValueError("excerpt exceeds the MCP byte limit; reduce limit")
            return result | {"untrusted": True}

    def call_paths(
        self,
        symbol: str,
        snapshot: str,
        direction: str = _INBOUND,
        depth: int = 12,
        cursor: str = "",
        limit: int = 25,
    ) -> Row:
        """Follow one static path per caller or callee. Check source_candidate steps and gaps."""

        def trace() -> Row:
            if direction not in _DIRECTIONS or not symbol:
                raise ValueError("use a definition ID and direction in or out")
            path = self.index.current()
            if snapshot != path.stem:
                raise ValueError("code snapshot changed; search again")
            with open_snapshot(path) as db:
                return {
                    "snapshot": path.stem,
                    **paths(db, symbol=symbol, inbound=direction == _INBOUND, depth=depth),
                }

        return self._page(("call_paths", symbol, snapshot, direction, depth), trace, cursor, limit)

    def change_impact(
        self,
        mode: str = ImpactMode.LOCAL,
        target: str | None = None,
        head: str | None = None,
        commit: str | None = None,
        changed_file: str = "",
        depth: int = 12,
        cursor: str = "",
        limit: int = 25,
        tests_only: bool = False,
    ) -> Row:
        """Find changed definitions, callers and tests on both sides of a Git comparison.

        Use local (HEAD to disk), branch (target to disk from merge-base), mr (target,
        submitted head), version (pinned commit to disk) or dependency (operator-selected
        dependency). Use changed_file to select one exact comparison path.
        Set tests_only for just the tests and their paths to changed definitions.
        Test paths are static. Check gaps on each side before relying on absence.
        """
        return self._page(
            ("change_impact", mode, target, head, commit, depth, changed_file, tests_only),
            lambda: self.index.impact(mode, target, head, commit, depth, changed_file, tests_only),
            cursor,
            limit,
        )
