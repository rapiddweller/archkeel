# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Serve the local Explorer snapshot over MCP stdio."""

from __future__ import annotations

import argparse
import asyncio
import json
import sys
from collections.abc import Callable
from contextlib import ExitStack
from pathlib import Path
from typing import TYPE_CHECKING, Annotated

from .cli.core_binary import installed_version, locate_core
from .cli.core_binding import ProjectRoot
from .cli.core_catalog import rule_catalog
from .cli.core_edit_schema import EditInput, contract_edit_schema
from .cli.core_explorer_identity import FingerprintResult, unpack_fingerprint
from .cli.core_help import contract_operations
from .explorer.snapshot.store import open_snapshot
from .explorer_activity import Connection
from .explorer_code_tools import open_code_tools
from .explorer_mcp_diagnostics import session_diagnostics
from .explorer_mcp_session import (
    _contract_edit_call,
    _contract_read_call,
    _contract_revision_call,
    _freshness_reason,
    _live_session,
    _Mode,
    _pinned_session,
    _rescan_call,
    _Session,
    _session_of,
    _target_session,
)
from .explorer_queries import Row, query
from .explorer_stories import list_stories, read_story, save_story
from .explorer_stories import story_template as template

if TYPE_CHECKING:
    from fastmcp import FastMCP


def _query_tools(server: FastMCP, source: Path | _Session, root: Path) -> None:
    active = _session_of(source)

    def overview(parent: str = "system", cursor: str = "", limit: int = 50) -> Row:
        """Show system parts, verdict and coverage for the active scan."""
        path, _, _ = active.current()
        return query(path, root, "overview", {"parent": parent, "cursor": cursor, "limit": limit})

    def map(
        parent: str = "system",
        view: str = "components",
        cursor: str = "",
        limit: int = 50,
        focus: str = "",
    ) -> Row:
        """Page the hierarchy, endpoints and relations of one scope.

        Map items can include physical_lines, import_targets and declared_interfaces.
        A lower_bound is a minimum. An absent measurement is unknown. Levels are
        review hints and never change a contract verdict."""
        path, map_pages, _ = active.current()
        return query(
            path,
            root,
            "map",
            {"parent": parent, "view": view, "cursor": cursor, "limit": limit, "focus": focus},
            map_pages=map_pages,
        )

    def children(parent: str = "system", cursor: str = "", limit: int = 50) -> Row:
        """List one page of children in the selected scope."""
        path, _, _ = active.current()
        return query(path, root, "children", {"parent": parent, "cursor": cursor, "limit": limit})

    def search(text: str, cursor: str = "", limit: int = 50, parent: str = "") -> Row:
        """Find elements by name or modules by file path, optionally within a map branch."""
        path, _, _ = active.current()
        return query(
            path, root, "search", {"text": text, "cursor": cursor, "limit": limit, "parent": parent}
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
        path, _, _ = active.current()
        return query(
            path,
            root,
            "relations",
            {
                "element": element,
                "direction": direction,
                "cursor": cursor,
                "limit": limit,
                **({"kind": kind} if kind else {}),
                **({"scope": scope} if scope else {}),
                **({"aggregate": aggregate} if aggregate else {}),
            },
        )

    def evidence(relation: str, limit: int = 200, cursor: str = "") -> Row:
        """Read the evidence locations for one relationship."""
        path, _, _ = active.current()
        return query(
            path, root, "evidence", {"relation": relation, "limit": limit, "cursor": cursor}
        )

    def source_excerpt(
        reference: str, limit: int = 24, start: int | None = None, snapshot: str | None = None
    ) -> Row:
        """Read a bounded source excerpt at an evidence location."""
        path, _, _ = active.current()
        if snapshot is not None and snapshot != path.stem:
            raise ValueError("snapshot changed; refresh the evidence")
        arguments: Row = {"reference": reference, "limit": limit}
        if start is not None:
            arguments["start"] = start
        return query(path, root, "source", arguments)

    source_excerpt.__name__ = "source"

    def story(id: str) -> Row:
        """Read checked story steps and their coverage."""
        path, _, _ = active.current()
        return query(path, root, "story", {"id": id})

    for operation in (overview, map, children, search, relations, evidence, source_excerpt, story):
        server.tool(operation)


def _verdict_tools(
    server: FastMCP,
    source: Path | _Session,
    root: Path,
    fingerprint: Callable[[], FingerprintResult] | None = None,
) -> None:
    active = _session_of(source)

    def page(view: str, **args: object) -> Row:
        path, _, _ = active.current()
        current, digests = unpack_fingerprint(fingerprint)
        return query(path, root, view, args, current=current, digests=digests)

    def verdict() -> Row:
        """Read the historical contract verdict and its freshness."""
        return page("verdict")

    def verify() -> Row:
        """Inspect the saved verdict. See session_info for verification capabilities."""
        return page("verify")

    def findings(
        rule: str = "",
        component: str = "",
        consumer: str = "",
        provider: str = "",
        cause: str = "",
        group_by: str = "",
        cursor: str = "",
        limit: int = 25,
    ) -> Row:
        """List one page of canonical violations or pair_cause groups (limit 1..100, default 25)."""
        return page(
            "findings",
            rule=rule,
            component=component,
            consumer=consumer,
            provider=provider,
            cause=cause,
            group_by=group_by,
            cursor=cursor,
            limit=limit,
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
        args = {"component": component, "cursor": cursor, "limit": limit}
        return page("windows", **args, draft_own_state=draft_own_state)

    def verification(cursor: str = "", limit: int = 25) -> Row:
        """Read rule verdicts, stream coverage, undecided accesses and premises (limit 1..200).

        A window and a collection gap with the same ID describe one observation.
        Follow access_causes for cited examples and access_conformance.items for all rows.
        """
        path, _, verification_cache = active.current()
        current, digests = unpack_fingerprint(fingerprint)
        return query(
            path,
            root,
            "verification",
            {"cursor": cursor, "limit": limit},
            current=current,
            digests=digests,
            verification_cache=verification_cache,
        )

    def rules(cursor: str = "", limit: int = 25) -> Row:
        """List rule verdicts, premise IDs and open window counts (limit 1..100, default 25)."""
        return page("rules", cursor=cursor, limit=limit)

    def proposals() -> Row:
        """Read the proposals of `archkeel init` (grants, operations, gaps): read-only, the same
        reply as GET /api/v1/proposals. Proposals are suggestions: an identity match only means the
        proposal belongs to this snapshot. It proves no authorization and no authentic measurement.
        A refusal has a named reason: identity_mismatch, tree_changed, tree_unknown, invalid or
        unreadable."""
        path, _, _ = active.current()
        current, _ = unpack_fingerprint(fingerprint)
        return query(path, root, "proposals", {}, current=current)

    def relationship_review(
        consumer: str = "",
        provider: str = "",
        component: str = "",
        direction: str = "",
        scope_only: bool = False,
        cursor: str = "",
        limit: int = 50,
        interface_operation: str = "",
        compact: bool = False,
        imports_only: bool = False,
    ) -> Row:
        """Review grants, accesses, findings and gaps. Start with compact=true to group rules
        and source locations by access. Follow next_cursor with the same filters (limit 1..200).
        Use imports_only=true for separate Rust import observations outside the Eval counts.
        Continuations link omitted declarations. Observed means an exact file-backed name.
        False means not seen here. Null means no measured scope is available.
        Check coverage and freshness before drawing conclusions about missing evidence.
        """
        path, _, _ = active.current()
        current, digests = unpack_fingerprint(fingerprint)
        return query(
            path,
            root,
            "relationship_review",
            {
                "consumer": consumer,
                "provider": provider,
                "component": component,
                "direction": direction,
                "scope_only": scope_only,
                "cursor": cursor,
                "limit": limit,
                "interface_operation": interface_operation,
                "compact": compact,
                "imports_only": imports_only,
            },
            current=current,
            digests=digests,
        )

    def rescan() -> Row:
        return _rescan_call(active, root, fingerprint)

    rescan.__doc__ = _freshness_reason(active.mode, active.can_rescan())[1]
    for operation in (verdict, verify, findings, unknowns, windows, rules, proposals, verification):
        server.tool(operation)
    server.tool(relationship_review)
    server.tool(rescan)
    if active.mode in (_Mode.LIVE_PART, _Mode.LIVE_SYSTEM) and active.can_rescan():
        server.tool(active.comparison)
    server.tool(rule_catalog)


def _story_tools(server: FastMCP, source: Path | _Session, root: Path) -> None:
    active = _session_of(source)

    def stories() -> list[Row]:
        """List saved stories checked against the active snapshot."""
        return list_stories(root, active.current()[0])

    def story_read(id: str) -> Row:
        """Read and check a saved story against the active snapshot."""
        return read_story(root, active.current()[0], id)

    def story_template(id: str, title: str, functions: list[str]) -> Row:
        """Start with the entry function. Use qualified names from search in path order.
        Add step notes, claim=true for interpretations, and external entries such as
        {"system":"postgresql","direction":"reads"}. Send the result to story_save(spec).
        """
        return template(root, active.current()[0], id, title, functions)

    def story_save(spec: Row) -> Row:
        """Create a new story from story_template and return its checked playback."""
        return save_story(root, active.current()[0], spec)

    server.tool(stories)
    server.tool(story_read)
    if active.mode in (_Mode.LIVE_PART, _Mode.LIVE_SYSTEM, _Mode.DISCOVERY):
        server.tool(story_template)
        server.tool(story_save)


def _contract_tools(
    server: FastMCP,
    root: Path,
    *,
    mode: _Mode,
    on_applied: Callable[[str, str, Row], None] | None = None,
) -> None:
    from .cli.core_contract import APPLIED, AUTHORIZATION, INITIAL_REVISION, OUTCOME_TABLE

    def contract_revision() -> Row:
        """Read the revision of the marker-6 contract that the next edit must carry."""
        return _contract_revision_call(root)

    def contract_read(component: str = "", include_documents: bool = True) -> Row:
        """Read the marker-6 contract tree and its current revision through the Core reader."""
        return _contract_read_call(root, component, include_documents)

    server.tool(contract_revision)
    server.tool(contract_read)
    if mode == _Mode.PINNED_SNAPSHOT:
        return
    hint = _freshness_reason(mode)[1]

    def contract_edit(expected_revision: str, edit: Annotated[Row, EditInput]) -> Row:
        """Send one typed edit to the one Contract Writer; the answer is always returned.

        An edit by an agent always returns authorized=false. A refusal names the cause
        (stale, invalid, unsafe, store or exists).
        Call contract_edit_schema(op) for nested fields.
        The active snapshot is not refreshed by an edit.
        """
        answer = _contract_edit_call(root, expected_revision, edit, hint=hint)
        after = answer.get("revision")
        if on_applied and answer["outcome"] == APPLIED.value and isinstance(after, str):
            on_applied(expected_revision, after, edit)
        return answer

    contract_edit.__doc__ = (
        (contract_edit.__doc__ or "")
        + f"\n{hint}\n({AUTHORIZATION}.) {OUTCOME_TABLE}.\n\n"
        + contract_operations(INITIAL_REVISION)
    )
    server.tool(contract_edit_schema)
    server.tool(contract_edit)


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
        parser.exit(
            2,
            "Install the MCP extra: pip install 'archkeel[mcp]' "
            "(or uv sync --extra mcp in a checkout).\n",
        )
    root = session.root.resolve(strict=True)
    with ExitStack() as lease:
        fingerprint: Callable[[], FingerprintResult] | None
        active: _Session | None
        if session.code:
            active = fingerprint = None
        elif session.target:
            from .cli.core_target import TargetRefused

            try:
                active = _target_session(root, lease)
            except TargetRefused as error:
                print(json.dumps({"issues": error.issues}), file=sys.stderr)
                raise SystemExit(2) from error
            fingerprint = None
        elif session.snapshot is not None:
            path = session.snapshot.resolve(strict=True)
            active, fingerprint = _pinned_session(path, root, session.config)
        else:
            from .cli.core_frame import CoreError

            try:
                active, root, fingerprint = _live_session(
                    root, session.config, session.system, lease, discovery=session.discovery
                )
            except (CoreError, OSError, ValueError) as error:
                print(json.dumps({"error": str(error)}), file=sys.stderr)
                raise SystemExit(2) from error
        if active is not None:
            lease.enter_context(open_snapshot(active.current()[0]))
            query(active.current()[0], root, "overview", {"limit": 1})
        server = FastMCP("ArchKeel Explorer", version=installed_version())
        from typing import TypeVar

        from fastmcp.server.middleware import CallNext, Middleware, MiddlewareContext

        connection: Connection | None = None

        def record(before: str, after: str, edit: Row) -> None:
            if connection:
                connection.applied(before, after, edit)

        async def session_info(expected_root: str = "") -> Row:
            """Inspect MCP server version, Core binary identity, session mode, and diagnostics."""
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
            )

        Message = TypeVar("Message")
        Result = TypeVar("Result")

        class Presence(Middleware):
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

        server.add_middleware(Presence())
        binary = active.binary if active is not None else locate_core()
        if binary is not None and not session.target and session.snapshot is None:
            code = open_code_tools(
                ProjectRoot.of(root, session.config),
                binary,
                session.system,
                dependency,
                lease,
                compare_root=peer,
            )
            for operation in code.operations():
                server.tool(operation)
        if active is not None:
            _query_tools(server, active, root)
            _verdict_tools(server, active, root, fingerprint)
            _story_tools(server, active, root)
            _contract_tools(server, root, mode=active.mode, on_applied=record)
        server.tool(session_info)
        server.run(transport="stdio", show_banner=False)


if __name__ == "__main__":
    main()
