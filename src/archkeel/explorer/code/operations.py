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
from copy import deepcopy
from enum import StrEnum
from pathlib import Path
from threading import Lock

from ...exchange.core_binding import ProjectRoot
from ..publish.current_store import InputCheck
from ..query.dispatch import query
from ..records.locations import Row
from ..records.pages import ANSWER_BYTES
from ..records.rows import row_iter
from ..snapshot.store import open_code_store
from ..source.call_evidence import CallQuery, DefinitionQuery, read_calls, read_definitions
from ..source.call_paths import inventory, paths
from ..source.collection_gaps import missing_name
from ..source.files import check_index_coverage, search_code
from ..source.graph import GraphQuery, graph_schema, query_graph
from ..source.impact_git import ImpactMode
from .callers import excerpt_arguments, read_callers
from .first_answer import IndexState, IndexStatus
from .impact import open_code_index

_INBOUND = "in"
_DIRECTIONS = (_INBOUND, "out")
_GAP_LIST_BYTES = 2048


def _merge_project_gaps(coverage: Row, limits: Row) -> Row:
    """Keep project gaps visible when name-search gap hits replace `collection_gaps`."""
    if "collection_gaps" not in limits or "collection_gaps" not in coverage:
        return limits
    existing = coverage["collection_gaps"]
    incoming = limits["collection_gaps"]
    if not isinstance(existing, list) or not isinstance(incoming, list):
        return limits
    pinned = [g for g in existing if isinstance(g, dict) and g.get("kind") == "project_gap"]
    candidates = (*pinned, *incoming) if pinned else tuple(incoming)
    merged: list[Row] = []
    remaining = _GAP_LIST_BYTES
    for item in candidates:
        size = len(json.dumps(item)) + 2
        if size <= remaining:
            merged.append(item)
            remaining -= size
        if remaining <= 0:
            break
    total = coverage.get("collection_gaps_total")
    if isinstance(total, int) and not isinstance(total, bool):
        truncated = len(merged) < total
    else:
        truncated = bool(candidates) or bool(limits.get("collection_gaps_truncated"))
    return limits | {"collection_gaps": merged, "collection_gaps_truncated": truncated}


class SearchScope(StrEnum):
    """The indexed record types that code_search accepts."""

    DEFINITIONS = "definitions"
    TESTS = "tests"
    CALLS = "calls"


class SearchAnswer(StrEnum):
    """What a code_search caller gets."""

    # Definition and written-call hits can answer while the code index builds.
    FIRST = "first"
    # The answer waits for the complete code index.
    COMPLETE = "complete"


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
        self._inventory: tuple[tuple[Path, Path], Row, frozenset[str]] | None = None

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
                # An early answer has no total: the code index can add rows.
                early = self._result.get("index_state", IndexState.COMPLETE) != IndexState.COMPLETE
                page = self._result | {
                    "analysis": self._key,
                    "items": items,
                    "returned": len(items),
                    "total_returned_by_scan": None if early else len(self._items),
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
        answer: SearchAnswer = SearchAnswer.FIRST,
    ) -> Row:
        """Find definitions, tests or written calls. Use file for an exact relative path.

        Use empty text and a file for an outline in line order. A matching call
        expression alone does not establish a target. Check resolution and reason.
        With answer "first", definitions and written calls, target not checked, can answer while
        the code index builds. The answer has index_state "building", no snapshot and no total.
        Calls in tests and nested definitions can be missing. Each early call row says
        "Target not checked." Call results have truncated true when the query omits written hits,
        or null while the full set is unknown. A search without hits, answer "complete", and
        scope "tests" wait for index_state "complete". Use "complete" for checked callers,
        a snapshot or a full file outline. Each new search checks the inputs once, at
        freshness_checked_at.
        With "name_in_code_with_gaps" in gaps, no definition has exactly this name, but the
        name is in code with a collection gap: name_at in coverage.collection_gaps gives the
        place, and its reason what is not known there. It can be a definition, a use or
        other text, for example a comment.
        "last_part_in_code_with_gaps": Outer.Inner was not found, only Inner at last_part_at.
        """
        scope = SearchScope(scope)
        answer = SearchAnswer(answer)
        definitions = scope != SearchScope.CALLS
        request = DefinitionQuery(text, file or None, tests_only=scope == SearchScope.TESTS)
        calls = CallQuery(text, file or None)

        def search(db: sqlite3.Connection) -> Row:
            found = read_definitions(db, request) if definitions else read_calls(db, calls)
            return {**found, "index_state": IndexState.COMPLETE}

        def explain(db: sqlite3.Connection) -> tuple[Row, set[str]]:
            return missing_name(db, self.index.project.path, request)

        def run() -> Row:
            check = self.index.check()
            if answer == SearchAnswer.FIRST and scope != SearchScope.TESTS:
                early_query = (
                    DefinitionQuery(text, file or None, code_layer=False) if definitions else calls
                )
                early = self.index.first.answer(early_query, check)
                if early is not None:
                    return early
            return self._live(check, search, explain if definitions else None)

        return self._page(("code_search", text, file, scope), run, cursor, limit)

    def callers(self, symbol: str, page: Path, cursor: str, retry: bool) -> Row:
        """List the direct call sites for Studio. Start a missing index and do not wait for it."""
        with self._lock:
            check = self.index.check()
            status = self.index.first.start(check, retry)
            answer: Row = {
                "index_state": status["state"],
                "error": status["error"],
                "checked_at": check.checked_at,
            }
            if status["state"] != IndexState.COMPLETE:
                return answer
            pair = self.index.current(check)
            root = self.index.project.path
            with open_code_store(*pair) as db:
                return answer | read_callers(
                    db,
                    symbol,
                    self.index.handle(*pair),
                    page,
                    cursor,
                    self._summary(db, pair),
                    lambda reference: query(
                        pair[0], root, "source", excerpt_arguments(reference), code_path=pair[1]
                    ),
                )

    def index_state(self) -> IndexStatus:
        """The state of the code index of this connection, for session_info."""
        return self.index.first.status()

    def code_source(
        self, snapshot: str, reference: str, limit: int = 20, start: int | None = None
    ) -> Row:
        """Read a hash-checked excerpt using a reference from code_search or call_paths."""
        with self._lock:
            check = self.index.check()
            base_path, code_path = self.index.current(check)
            if snapshot != self.index.handle(base_path, code_path):
                raise ValueError("code snapshot changed; search again")
            args: Row = {"reference": reference, "limit": limit}
            if start is not None:
                args["start"] = start
            result = query(
                base_path, self.index.project.path, "source", args, code_path=code_path
            ) | {
                "freshness_checked_at": check.checked_at,
                "untrusted": True,
                "snapshot": snapshot,
            }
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

        For missing_caller, use code_search with scope="calls" to see written sites.
        Check the resolution, binding and gaps. A source candidate is not a runtime proof.
        """

        def trace() -> Row:
            if direction not in _DIRECTIONS or not symbol:
                raise ValueError("use a definition ID and direction in or out")
            check = self.index.check()
            base_path, code_path = self.index.current(check)
            if snapshot != self.index.handle(base_path, code_path):
                raise ValueError("code snapshot changed; search again")
            with open_code_store(base_path, code_path) as db:
                return {
                    "snapshot": snapshot,
                    "freshness_checked_at": check.checked_at,
                    **paths(
                        db,
                        symbol=symbol,
                        inbound=direction == _INBOUND,
                        depth=depth,
                        summary=self._summary(db, (base_path, code_path)),
                    ),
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

    def _summary(
        self, db: sqlite3.Connection, pair: tuple[Path, Path]
    ) -> tuple[Row, frozenset[str]]:
        if self._inventory is None or self._inventory[0] != pair:
            gaps: set[str] = set()
            coverage = inventory(db, gaps)
            self._inventory = pair, coverage, frozenset(gaps)
        _, coverage, observed = self._inventory
        return deepcopy(coverage), observed

    def _live(
        self,
        check: InputCheck,
        operation: Callable[[sqlite3.Connection], Row],
        explain: Callable[[sqlite3.Connection], tuple[Row, set[str]]] | None = None,
    ) -> Row:
        base_path, code_path = self.index.current(check)
        with open_code_store(base_path, code_path) as db:
            result = operation(db)
            coverage, gaps = self._summary(db, (base_path, code_path))
            if explain is not None:
                limits, notes = explain(db)
                coverage |= _merge_project_gaps(coverage, limits)
                gaps |= notes
            return {
                "snapshot": self.index.handle(base_path, code_path),
                "freshness_checked_at": check.checked_at,
                **result,
                "coverage": coverage,
                "gaps": sorted(gaps),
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
                self.index.check(),
                lambda db: check_index_coverage(
                    db, self.index.project.path, paths or [], scopes or []
                ),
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

        def search(db: sqlite3.Connection) -> Row:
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
            lambda: self._live(self.index.check(), search),
            cursor,
            limit,
        )

    def get_graph_schema(self) -> Row:
        """List the supported read-only graph patterns, properties and evidence kinds."""
        return {**graph_schema()}

    def query_graph(
        self,
        query: str,
        parameters: dict[str, str | int | float | bool | None] | None = None,
        cursor: str = "",
        limit: int = 25,
    ) -> Row:
        """Run a bounded read-only Cypher pattern."""

        def read(db: sqlite3.Connection) -> Row:
            return {**query_graph(db, GraphQuery(query, parameters or {}))}

        return self._page(
            ("query_graph", query, parameters),
            lambda: self._live(self.index.check(), read),
            cursor,
            limit,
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
