# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bounded code analysis operations for a live Explorer connection."""

from __future__ import annotations

import hashlib
import json
import sqlite3
from collections.abc import Callable
from contextlib import ExitStack
from enum import StrEnum
from pathlib import Path
from threading import Lock

from ...exchange.core_binding import ProjectRoot
from ..query.dispatch import query
from ..records.locations import Row
from ..records.pages import ANSWER_BYTES
from ..records.rows import row_iter
from ..snapshot.store import open_code_store
from ..source.call_evidence import ALL_ELEMENTS_CTE, ALL_REL_EVIDENCE_CTE, ALL_RELATIONS_CTE
from ..source.call_paths import inventory, paths
from ..source.files import check_index_coverage, search_code
from ..source.impact_git import ImpactMode
from .graph import graph_schema, query_graph
from .impact import open_code_index

_INBOUND = "in"
_DIRECTIONS = (_INBOUND, "out")


class SearchScope(StrEnum):
    """The indexed record types that code_search accepts."""

    DEFINITIONS = "definitions"
    TESTS = "tests"
    CALLS = "calls"


def open_code_tools(
    project: ProjectRoot,
    binary: Path,
    system: bool,
    dependency: Path | None,
    lease: ExitStack,
    *,
    compare_root: Path | None = None,
) -> _CodeTools:
    """Keep the live index and page state private to one connection."""
    return _CodeTools(project, binary, system, dependency, lease, compare_root)


class _CodeTools:
    """Keep the last analysis for paging without replacing the active verification run."""

    def __init__(
        self,
        project: ProjectRoot,
        binary: Path,
        system: bool,
        dependency: Path | None,
        lease: ExitStack,
        compare_root: Path | None,
    ) -> None:
        self._peer = compare_root
        self.index = open_code_index(project, binary, system, dependency, lease)
        self._lock = Lock()
        self._key = ""
        self._args: tuple[object, ...] = ()
        self._result: Row = {}
        self._items: list[Row] = []

    def operations(self) -> tuple[Callable[..., Row], ...]:
        """Only these operations are available on a live connection."""
        return (
            self.code_search,
            self.code_source,
            self.call_paths,
            self.change_impact,
            self.check_index_coverage,
            self.search_code,
            self.get_graph_schema,
            self.query_graph,
            self.compare_graphs,
        )

    def _page(
        self, args: tuple[object, ...], run: Callable[[], Row], cursor: str, limit: int
    ) -> Row:
        if not 1 <= limit <= 100:
            raise ValueError("limit must be between 1 and 100")
        with self._lock:
            offset = 0
            if not cursor:
                answer = run()
                rows = list(row_iter(answer.pop("items")))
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
                if len(json.dumps(page).encode()) <= ANSWER_BYTES:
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
            base_path, code_path, checked_at = self.index.current(include_checked_at=True)
            checked = {"freshness_checked_at": checked_at} if checked_at is not None else {}
            with open_code_store(base_path, code_path) as db:
                if scope == SearchScope.CALLS:
                    rows = db.execute(
                        f"WITH {ALL_RELATIONS_CTE}, {ALL_REL_EVIDENCE_CTE}, "
                        "first_ev AS (SELECT relation_id, ref_id, path, line "
                        "FROM all_rel_ev WHERE seq=0) "
                        "SELECT r.id, json_extract(r.body,'$.expression') AS expression, r.kind, "
                        "r.source AS caller, r.target AS callee, "
                        "r.resolution AS resolution, "
                        "json_extract(r.body,'$.reason') AS reason, "
                        "fe.ref_id AS reference, fe.path AS path, fe.line AS line, "
                        "r.part AS part FROM all_rel r "
                        "LEFT JOIN first_ev fe ON fe.relation_id=r.id "
                        "WHERE r.kind='call' "
                        "AND instr(lower(expression),lower(?))>0 "
                        "AND (?='' OR path=?) ORDER BY path, line, r.id LIMIT 1001",
                        (text, file, file),
                    ).fetchall()
                else:
                    clauses = [
                        "id GLOB 'definition[:@]*'",
                        "(source_loc_id IS NOT NULL OR "
                        "json_type(body,'$.declaration_evidence')='array')",
                    ]
                    params: list[object] = []
                    if text:
                        clauses.append("instr(lower(name),lower(?))>0")
                        params.append(text)
                    if file:
                        clauses.append(
                            "coalesce(loc_path, "
                            "json_extract(body,'$.declaration_evidence[0].path'))=?"
                        )
                        params.append(file)
                    if scope == SearchScope.TESTS:
                        clauses.append("is_test=1")
                    rows = db.execute(
                        f"WITH {ALL_ELEMENTS_CTE} "
                        "SELECT id, name, kind, "
                        "coalesce(loc_ref, "
                        "json_extract(body,'$.declaration_evidence[0].reference')) AS reference, "
                        "is_test, part, "
                        "coalesce(loc_path, "
                        "json_extract(body,'$.declaration_evidence[0].path')) AS path, "
                        "coalesce(loc_line, "
                        "json_extract(body,'$.declaration_evidence[0].line')) AS line, "
                        "coalesce(body_end_line, loc_end_line, "
                        "json_extract(body,'$.declaration_evidence[0].end_line')) AS end_line "
                        f"FROM all_el WHERE {' AND '.join(clauses)} "
                        "ORDER BY path, line, id LIMIT 1001",
                        params,
                    ).fetchall()
                items: list[Row] = [dict(row) for row in rows[:1000]]
                for item in items:
                    if item.get("is_test") is not None:
                        item["is_test"] = bool(item["is_test"])
                gaps: set[str] = set()
                coverage = inventory(db, gaps)
                return {
                    "snapshot": base_path.stem,
                    **checked,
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
            base_path, code_path, checked_at = self.index.current(include_checked_at=True)
            if snapshot != base_path.stem:
                raise ValueError("code snapshot changed; search again")
            args: Row = {"reference": reference, "limit": limit}
            if start is not None:
                args["start"] = start
            checked = {"freshness_checked_at": checked_at} if checked_at is not None else {}
            result = (
                query(base_path, self.index.project.path, "source", args, code_path=code_path)
                | checked
                | {"untrusted": True}
            )
            if len(json.dumps(result).encode()) > ANSWER_BYTES:
                raise ValueError("excerpt exceeds the MCP byte limit; reduce limit")
            return result

    def call_paths(
        self,
        symbol: str,
        snapshot: str,
        direction: str = _INBOUND,
        depth: int = 12,
        cursor: str = "",
        limit: int = 25,
    ) -> Row:
        """List direct call sites and one shortest path per indirect caller or callee.

        Check the resolution, binding and gaps. A source candidate is not a runtime proof.
        """

        def trace() -> Row:
            if direction not in _DIRECTIONS or not symbol:
                raise ValueError("use a definition ID and direction in or out")
            base_path, code_path, checked_at = self.index.current(include_checked_at=True)
            if snapshot != base_path.stem:
                raise ValueError("code snapshot changed; search again")
            checked = {"freshness_checked_at": checked_at} if checked_at is not None else {}
            with open_code_store(base_path, code_path) as db:
                return {
                    "snapshot": base_path.stem,
                    **checked,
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

    def _live(self, operation: Callable[[sqlite3.Connection, str], Row], expected: str = "") -> Row:
        base_path, code_path, checked_at = self.index.current(include_checked_at=True)
        if expected and expected != base_path.stem:
            raise ValueError("code snapshot changed; search again")
        checked = {"freshness_checked_at": checked_at} if checked_at is not None else {}
        with open_code_store(base_path, code_path) as db:
            result = operation(db, base_path.stem.split("-", 1)[0])
            gaps: set[str] = set()
            coverage = inventory(db, gaps)
            return {
                "snapshot": base_path.stem,
                **checked,
                "coverage": coverage,
                "gaps": sorted(gaps),
                **result,
            }

    def check_index_coverage(
        self,
        paths: list[str] | None = None,
        scopes: list[str] | None = None,
        cursor: str = "",
        limit: int = 25,
    ) -> Row:
        """Inspect files or directory scopes, including exclusions and missing evidence."""
        return self._page(
            ("check_index_coverage", paths, scopes),
            lambda: self._live(
                lambda db, _: check_index_coverage(
                    db, self.index.project.path, paths or [], scopes or []
                )
            ),
            cursor,
            limit,
        )

    def search_code(
        self,
        pattern: str,
        regex: bool = False,
        paths: list[str] | None = None,
        file_pattern: str = "",
        case_sensitive: bool = True,
        context: int = 0,
        cursor: str = "",
        limit: int = 25,
    ) -> Row:
        """Find text in local project files. Use code_search for indexed names and calls."""

        def search(db: sqlite3.Connection, _: str) -> Row:
            return search_code(
                db,
                self.index.project.path,
                pattern,
                regex,
                paths or [],
                file_pattern,
                case_sensitive,
                context,
            )

        return self._page(
            ("search_code", pattern, regex, paths, file_pattern, case_sensitive, context),
            lambda: self._live(search),
            cursor,
            limit,
        )

    def get_graph_schema(self) -> Row:
        """List the supported read-only graph patterns, properties and evidence kinds."""
        return graph_schema()

    def query_graph(
        self, query: str, parameters: Row | None = None, cursor: str = "", limit: int = 25
    ) -> Row:
        """Run a bounded read-only Cypher pattern."""

        def read(db: sqlite3.Connection, _: str) -> Row:
            return query_graph(db, query, parameters or {})

        return self._page(
            ("query_graph", query, parameters), lambda: self._live(read), cursor, limit
        )

    def compare_graphs(
        self,
        mode: str = "local",
        base: str = "",
        target: str = "",
        kinds: list[str] | None = None,
        paths: list[str] | None = None,
        cursor: str = "",
        limit: int = 25,
    ) -> Row:
        """Compare local HEAD, version/branch base, mr base/target, dependency, repository or
        two named session snapshots. kinds accepts node, edge and gap. Inspect both coverages."""
        return self._page(
            ("compare_graphs", mode, base, target, kinds, paths),
            lambda: self.index.compare_graphs(
                mode, base, target, kinds or [], paths or [], self._peer
            ),
            cursor,
            limit,
        )
