# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Serve the local Explorer snapshot over MCP stdio."""

from __future__ import annotations

import argparse
import asyncio
import json
from collections.abc import Callable, Mapping
from contextlib import ExitStack
from functools import partial
from pathlib import Path
from typing import TYPE_CHECKING, Literal, Protocol, TypeVar

from ...exchange.core_binary import installed_version, locate_core
from ...exchange.core_binding import ProjectRoot
from ...exchange.core_catalog import rule_catalog
from ..code.operations import open_code_tools
from ..query.activity import Connection
from ..query.dispatch import query
from ..records.locations import Row
from ..review.engineering import EngineeringView
from ..snapshot.core_explorer_identity import FingerprintResult
from ..snapshot.store import open_snapshot
from ..stories.library import list_stories, read_story, save_story
from ..stories.library import story_template as template
from .contract import contract_handlers
from .diagnostics import missing_extra_recovery, session_diagnostics
from .limitations import limitations_tool
from .session import (
    _live_session,
    _Mode,
    _pinned_session,
    _Session,
    _session_of,
    _target_session,
    blocked,
    read_session_page,
    rescan_tools,
)

if TYPE_CHECKING:
    from fastmcp import FastMCP

    class _NamedTool(Protocol):
        @property
        def name(self) -> str: ...

    Request = TypeVar("Request", bound=_NamedTool)


def _query_tools(server: FastMCP, session: Path | _Session, root: Path) -> None:
    page = partial(read_session_page, _session_of(session), root, None)

    def overview(parent: str = "system", cursor: str = "", limit: int = 50) -> Row:
        """Read coverage.parts and gaps. files_indexed counts module paths, not all files."""
        return page("overview", parent=parent, cursor=cursor, limit=limit)

    def map(
        parent: str = "system",
        view: str = "components",
        cursor: str = "",
        limit: int = 50,
        focus: str = "",
        hide_tests: bool = False,
    ) -> Row:
        """Use view='hierarchy' and hide_tests=True for the default Discovery map.
        Follow next_cursor and aggregate links. Inline tests can remain.
        physical_lines, import_targets and declared_interfaces are optional. Missing means unknown.
        A lower_bound is a minimum. Levels are review hints, not verdicts."""
        return page(
            "map",
            parent=parent,
            view=view,
            cursor=cursor,
            limit=limit,
            focus=focus,
            hide_tests=hide_tests,
        )

    def children(parent: str = "system", cursor: str = "", limit: int = 50) -> Row:
        """List one page of children in the selected scope."""
        return page("children", parent=parent, cursor=cursor, limit=limit)

    def search(
        text: str, cursor: str = "", limit: int = 50, parent: str = "", hide_tests: bool = False
    ) -> Row:
        """Match names, paths or languages. Missing call and typing counts are unknown."""
        return page(
            "search", text=text, cursor=cursor, limit=limit, parent=parent, hide_tests=hide_tests
        )

    def relations(
        element: str = "",
        direction: str = "both",
        cursor: str = "",
        limit: int = 50,
        kind: str = "",
        aggregate: str = "",
        scope: str = "",
    ) -> Row:
        """List edge evidence or use scope="unlinked_calls" for open calls across descendants."""
        return page(
            "relations",
            element=element,
            direction=direction,
            cursor=cursor,
            limit=limit,
            kind=kind or None,
            scope=scope or None,
            aggregate=aggregate or None,
        )

    def evidence(relation: str, limit: int = 200, cursor: str = "") -> Row:
        """Read the evidence locations for one relationship."""
        return page("evidence", relation=relation, limit=limit, cursor=cursor)

    def source(
        reference: str, limit: int = 24, start: int | None = None, snapshot: str | None = None
    ) -> Row:
        """Read a bounded source excerpt at an evidence location."""
        return page("source", expected=snapshot, reference=reference, limit=limit, start=start)

    def story(id: str) -> Row:
        """Read checked story steps and their coverage."""
        return page("story", id=id)

    for operation in (overview, map, children, search, relations, evidence, source, story):
        server.tool(operation)


def _verdict_tools(
    server: FastMCP,
    source: Path | _Session,
    root: Path,
    fingerprint: Callable[[], FingerprintResult] | None = None,
) -> None:
    active = _session_of(source)

    page = partial(read_session_page, active, root, fingerprint)

    def engineering_review(
        view: EngineeringView = EngineeringView.FINDINGS,
        snapshot: str = "",
        component: str = "",
        question: str = "",
        principle: str = "",
        rule: str = "",
        declaration: str = "",
        cursor: str = "",
        limit: int = 8,
        hide_tests: bool = False,
        section: Literal["", "engineering"] = "",
        detail_row: str = "",
        detail_cursor: str = "",
    ) -> Row:
        """Find prompts and tools via view=catalog with principle=SPOT or question=Q11.
        In Discovery use view=coupling for imports and children for observed declarations.
        Surface and dependencies need components. Filter view=findings by question or rule.
        Use view=contract with rule, declaration or component to follow published evidence.
        Select section=engineering to read only observations, coverage and holds.
        Finding links cite the published contract reference, not proof that the declaration exists.
        verified identifies the scan type. Read check_status_counts even for zero files.
        Pass snapshot to bind follow-ups to this scan. Page with next_cursor and limit 1..25.
        For a truncated row, pass detail_row and page its text with detail_cursor."""
        return page(
            "engineering_review",
            view=view,
            expected=snapshot or None,
            component=component,
            question=question,
            principle=principle,
            rule=rule,
            declaration=declaration,
            section=section,
            detail_row=detail_row,
            detail_cursor=detail_cursor,
            hide_tests=hide_tests,
            cursor=cursor,
            limit=limit,
        )

    def verdict() -> Row:
        """Read the historical contract verdict and its freshness."""
        return page("verdict")

    def verify() -> Row:
        """Inspect the saved verdict. See session_info for verification capabilities."""
        return page("verify")

    def findings(
        rule: str = "",
        component: str = "",
        consumer: str | None = None,
        provider: str | None = None,
        cause: str = "",
        group_by: str = "",
        cursor: str = "",
        limit: int = 25,
        match: str | None = None,
        snapshot: str | None = None,
        observed_binding: str | None = None,
        detail_row: str = "",
        detail_cursor: str = "",
    ) -> Row:
        """Group by pair and cause with group_by=pair_cause. Use group_by=pair_binding to
        rank repeated accesses by observed binding. For details set match to the grouping,
        copy cause, endpoints and observed_binding if present. Omit null values to match
        only null. Keep the same snapshot and rule filters. Limit 1..100, default 25.
        For a row with detail_truncated, pass its finding_row as detail_row. Follow detail_cursor.
        Join the text parts in order and decode the JSON to recover the complete finding."""
        return page(
            "findings",
            expected=snapshot,
            rule=rule,
            component=component,
            cause=cause,
            cursor=cursor,
            limit=limit,
            consumer=consumer,
            provider=provider,
            group_by=group_by or None,
            match=match,
            observed_binding=observed_binding,
            detail_row=detail_row or None,
            detail_cursor=detail_cursor or None,
        )

    def unknowns(kind: str = "", cursor: str = "", limit: int = 25) -> Row:
        """List undecided rules and coverage or contract gaps (limit 1..100, default 25)."""
        return page("unknowns", kind=kind, cursor=cursor, limit=limit)

    def windows(
        component: str = "", cursor: str = "", limit: int = 25, draft_own_state: bool = False
    ) -> Row:
        """List windows (limit 1..200). Set component and draft_own_state for a proposal.

        Concatenate site.sites and site.excluded separately in page order. Send site, id,
        premise_id and rationale to contract_edit with op add_window_class. Only a human
        GitHub review can approve the unique writes. Excluded sites stay open.
        """
        return page(
            "windows",
            component=component,
            cursor=cursor,
            limit=limit,
            draft_own_state=draft_own_state,
        )

    def verification(cursor: str = "", limit: int = 25, snapshot: str | None = None) -> Row:
        """Read rule verdicts, stream coverage, undecided accesses and premises (limit 1..200).

        Pass snapshot on later pages. A window and a gap with the same ID are one observation.
        For equal collector messages, follow diagnostic_group across pages to diagnostic_total.
        Keep each gap ID and location. A shared diagnostic does not establish a dependency.
        Follow access_causes for cited examples and access_conformance.items for all rows.
        """
        return page("verification", expected=snapshot, cursor=cursor, limit=limit)

    def rules(cursor: str = "", limit: int = 25, snapshot: str | None = None) -> Row:
        """List rule verdicts, premise IDs and open window counts (limit 1..100, default 25)."""
        return page("rules", expected=snapshot, cursor=cursor, limit=limit)

    def proposals() -> Row:
        """Read `archkeel init` suggestions as in GET /api/v1/proposals.
        An identity match only means the proposal belongs to this snapshot.
        It proves neither authorization nor authentic measurement."""
        return page("proposals")

    def relationship_review(
        consumer: str = "",
        provider: str = "",
        component: str = "",
        direction: str = "",
        scope_only: bool = False,
        cursor: str = "",
        limit: int = 50,
        interface_operation: str = "",
        definition: str = "",
        compact: bool = False,
        imports_only: bool = False,
        snapshot: str | None = None,
    ) -> Row:
        """Review grants, accesses, findings and gaps. Start with compact=true to group rules
        and source locations by access. Follow next_cursor with the same filters (limit 1..200).
        Use imports_only=true for separate Rust import observations outside the Eval counts.
        definition=<id> with provider keeps operations bound to it or with no observed definition.
        Continuations link omitted declarations. Observed means an exact file-backed name.
        False means not seen here. Null means no measured scope is available.
        Check coverage and freshness before drawing conclusions about missing evidence.
        """
        return page(
            "relationship_review",
            expected=snapshot,
            consumer=consumer,
            provider=provider,
            component=component,
            direction=direction,
            scope_only=scope_only,
            cursor=cursor,
            limit=limit,
            interface_operation=interface_operation,
            definition=definition,
            compact=compact,
            imports_only=imports_only,
        )

    readings = (verdict, verify, findings, unknowns, windows, rules, proposals, verification)
    for operation in (*readings, engineering_review, relationship_review):
        server.tool(operation)
    for tool in rescan_tools(active, root, fingerprint):
        server.tool(tool)
    limitations_tool(server.tool, page)
    if active.verifies and active.has_rescan_recipe():
        server.tool(active.comparison)
    server.tool(rule_catalog)


def _contract_tools(
    server: FastMCP,
    root: Path,
    *,
    mode: _Mode,
    active: _Session | None = None,
    on_applied: Callable[[str, str, Row], None] | None = None,
) -> None:
    for operation in contract_handlers(root, mode=mode, active=active, on_applied=on_applied):
        server.tool(operation)


def _story_tools(server: FastMCP, source: Path | _Session, root: Path) -> None:
    active = _session_of(source)

    def stories() -> list[Row]:
        """List saved stories checked against the active snapshot."""
        return list_stories(root, active.current().path)

    def story_read(id: str, snapshot: str | None = None) -> Row:
        """Read a saved story and check its steps against the selected snapshot."""
        return read_story(root, active.current(snapshot).path, id)

    def story_template(id: str, title: str, functions: list[str]) -> Row:
        """Start with the entry function. Use qualified names from search in path order.
        Add step notes, claim=true for interpretations, and external entries such as
        {"system":"postgresql","direction":"reads"}. Send the result to story_save(spec).
        """
        return template(root, active.current().path, id, title, functions)

    def story_save(spec: Row) -> Row:
        """Create a new story from story_template and return its checked playback."""
        return save_story(root, active.current().path, spec)

    server.tool(stories)
    server.tool(story_read)
    if active.mode in (_Mode.LIVE_PART, _Mode.LIVE_SYSTEM, _Mode.DISCOVERY):
        server.tool(story_template)
        server.tool(story_save)


def main() -> None:
    """Bind a trusted snapshot or live verification recipe before the client connects."""
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=False)
    source.add_argument("--snapshot", type=Path)
    source.add_argument("--target", action="store_true")
    source.add_argument("--discovery", action="store_true")
    source.add_argument("--code", action="store_true", help="Scan on demand for code queries only.")
    parser.add_argument("--root", required=True, type=Path)
    parser.add_argument("--config")
    parser.add_argument("--system", action="store_true")
    parser.add_argument("--dependency-root", type=Path)
    parser.add_argument(
        "--compare-root", type=Path, help="Bind a second live repository as graph baseline."
    )
    session = parser.parse_args()
    if (session.compare_root or session.dependency_root) and (
        session.target or session.snapshot is not None
    ):
        parser.error("--compare-root and --dependency-root require a live source session")
    peer = session.compare_root.resolve(strict=True) if session.compare_root else None
    dependency = session.dependency_root.resolve(strict=True) if session.dependency_root else None
    if session.target and (session.config is not None or session.system):
        parser.error("--target reads the contract tree; omit --config and --system")
    if session.discovery and session.system:
        parser.error("--discovery and --system select different modes")
    if session.snapshot is not None and session.system:
        parser.error("--snapshot reads a pinned file; omit --system")
    try:
        from fastmcp import FastMCP
    except ModuleNotFoundError as error:
        if error.name != "fastmcp":
            raise
        parser.exit(2, missing_extra_recovery() + "\n")
    root = session.root.resolve(strict=True)
    with ExitStack() as lease:
        fingerprint: Callable[[], FingerprintResult] | None
        active: _Session | None
        if session.code:
            active = fingerprint = None
        elif session.target:
            from ..publish.target_refusal import TargetRefused

            try:
                active = _target_session(root, lease)
            except TargetRefused as error:
                parser.exit(2, json.dumps({"issues": error.issues}) + "\n")
            fingerprint = None
        elif session.snapshot is not None:
            path = session.snapshot.resolve(strict=True)
            active, fingerprint = _pinned_session(path, root, session.config)
        else:
            from ...exchange.core_json import CoreError

            try:
                active, root, fingerprint = _live_session(
                    root,
                    session.config,
                    session.system,
                    lease,
                    discovery=session.discovery,
                    background=True,
                )
            except (CoreError, OSError, ValueError) as error:
                parser.exit(2, json.dumps({"error": str(error)}) + "\n")
        if active is not None and (session.target or session.snapshot is not None):
            path = active.current().path
            if session.snapshot is not None:
                lease.enter_context(open_snapshot(path))
            query(path, root, "overview", {"limit": 1})
        from fastmcp.server.middleware import CallNext, Middleware, MiddlewareContext

        server = FastMCP("ArchKeel Explorer", version=installed_version())
        connection: Connection | None = None

        def record(before: str, after: str, edit: Row) -> None:
            if connection:
                connection.applied(before, after, edit)

        index_state: Callable[[], Mapping[str, object]] | None = None

        async def session_info(expected_root: str = "") -> Row:
            """Check the worktree and capabilities. Wait for scan_state=ready for snapshot tools."""
            names = [tool.name for tool in await server.list_tools()]
            return await asyncio.to_thread(
                session_diagnostics,
                active,
                root,
                fingerprint=fingerprint,
                registered_tools=names,
                expected_root=expected_root,
                core_binary_path=binary,
                system=session.system,
                code_index=index_state() if index_state is not None else None,
            )

        Message = TypeVar("Message")
        Result = TypeVar("Result")

        class SessionMiddleware(Middleware):
            async def on_message(
                self, context: MiddlewareContext[Message], call_next: CallNext[Message, Result]
            ) -> Result:
                # Both the initialize and the discover protocol populate the session.
                ctx = context.fastmcp_context
                params = ctx.session.client_params if ctx is not None else None
                nonlocal connection
                if connection is None and params is not None:
                    client = " ".join(params.client_info.name.split())[:64] or "MCP client"
                    connection = lease.enter_context(Connection(root, client).lease())
                return await call_next(context)

            async def on_call_tool(
                self, context: MiddlewareContext[Request], call_next: CallNext[Request, Result]
            ) -> Result:
                if active is not None and context.message.name != session_info.__name__:
                    if reason := await asyncio.to_thread(blocked, active, context.message.name):
                        from fastmcp.exceptions import ToolError

                        raise ToolError(reason)
                return await call_next(context)

        server.add_middleware(SessionMiddleware())
        binary = active.binary if active is not None else locate_core()
        if binary is not None and not session.target and session.snapshot is None:
            project = ProjectRoot.of(root, session.config)
            code = open_code_tools(
                project, binary, session.system, dependency, lease, compare_root=peer
            )
            for operation in code.operations():
                server.tool(operation)
            index_state = code.index_state
        if active is not None:
            _query_tools(server, active, root)
            _verdict_tools(server, active, root, fingerprint)
            _story_tools(server, active, root)
            _contract_tools(server, root, mode=active.mode, active=active, on_applied=record)
        server.tool(session_info)
        server.run(transport="stdio", show_banner=False)
