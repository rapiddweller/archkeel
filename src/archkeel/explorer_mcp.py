# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Serve the local Explorer snapshot over MCP stdio."""

from __future__ import annotations

import argparse
import json
import sys
from collections.abc import Callable
from contextlib import ExitStack
from pathlib import Path
from typing import TYPE_CHECKING

from .cli.core_binary import installed_version
from .cli.core_catalog import rule_catalog
from .cli.core_help import CONTRACT_OPERATIONS
from .explorer.snapshot.store import open_snapshot
from .explorer_mcp_diagnostics import EXISTING_MCP_TOOLS, register_session_diagnostics
from .explorer_mcp_session import (
    _contract_edit_call,
    _contract_read_call,
    _contract_revision_call,
    _FingerprintResult,
    _live_session,
    _pinned_session,
    _rescan_call,
    _Session,
    _session_of,
    _target_session,
    _unpack_fingerprint,
)
from .explorer_queries import Row, query
from .explorer_stories import list_stories, read_story, save_story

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
        """Find elements by name, or find modules within a map branch."""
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
    fingerprint: Callable[[], _FingerprintResult] | None = None,
) -> None:
    active = _session_of(source)

    def verdict() -> Row:
        """Read the historical contract verdict and its freshness."""
        path, _, _ = active.current()
        current, digests = _unpack_fingerprint(fingerprint)
        return query(path, root, "verdict", {}, current=current, digests=digests)

    def verify() -> Row:
        """Inspect the saved verdict. Run rescan or validate for a current verification."""
        path, _, _ = active.current()
        current, digests = _unpack_fingerprint(fingerprint)
        return query(path, root, "verify", {}, current=current, digests=digests)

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
        path, _, _ = active.current()
        current, digests = _unpack_fingerprint(fingerprint)
        return query(
            path,
            root,
            "findings",
            {
                "rule": rule,
                "component": component,
                "consumer": consumer,
                "provider": provider,
                "cause": cause,
                "group_by": group_by,
                "cursor": cursor,
                "limit": limit,
            },
            current=current,
            digests=digests,
        )

    def unknowns(kind: str = "", cursor: str = "", limit: int = 25) -> Row:
        """List undecided rules and coverage or contract gaps (limit 1..100, default 25)."""
        path, _, _ = active.current()
        current, digests = _unpack_fingerprint(fingerprint)
        return query(
            path,
            root,
            "unknowns",
            {"kind": kind, "cursor": cursor, "limit": limit},
            current=current,
            digests=digests,
        )

    def windows(component: str = "", cursor: str = "", limit: int = 25) -> Row:
        """List published windows, optionally filtered by component (limit 1..200, default 25)."""
        path, _, _ = active.current()
        current, digests = _unpack_fingerprint(fingerprint)
        return query(
            path,
            root,
            "windows",
            {"component": component, "cursor": cursor, "limit": limit},
            current=current,
            digests=digests,
        )

    def verification(cursor: str = "", limit: int = 25) -> Row:
        """Read rule verdicts, stream coverage, undecided accesses and premises (limit 1..200).

        A window and a collection gap with the same ID describe one observation.
        Follow access_causes for cited examples and access_conformance.items for all rows.
        """
        path, _, verification_cache = active.current()
        current, digests = _unpack_fingerprint(fingerprint)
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
        path, _, _ = active.current()
        current, digests = _unpack_fingerprint(fingerprint)
        return query(
            path,
            root,
            "rules",
            {"cursor": cursor, "limit": limit},
            current=current,
            digests=digests,
        )

    def proposals() -> Row:
        """Read the proposals of `archkeel init` (grants, operations, gaps): read-only, the same
        reply as GET /api/v1/proposals. Proposals are suggestions: an identity match only means the
        proposal belongs to this snapshot. It proves no authorization and no authentic measurement.
        A refusal has a named reason: identity_mismatch, tree_changed, tree_unknown, invalid or
        unreadable."""
        path, _, _ = active.current()
        current, _ = _unpack_fingerprint(fingerprint)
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
    ) -> Row:
        """Review scoped contract grants, observed accesses, findings, and gaps (limit 1..200)."""
        path, _, _ = active.current()
        current, digests = _unpack_fingerprint(fingerprint)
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
            },
            current=current,
            digests=digests,
        )

    def rescan() -> Row:
        """Run a fresh verification scan and atomically swap the active MCP snapshot."""
        return _rescan_call(active, root, fingerprint)

    for operation in (
        verdict,
        verify,
        findings,
        unknowns,
        windows,
        rules,
        proposals,
        verification,
        relationship_review,
        rescan,
    ):
        server.tool(operation)
    server.tool(rule_catalog)


def _story_tools(server: FastMCP, source: Path | _Session, root: Path) -> None:
    active = _session_of(source)

    def stories() -> list[Row]:
        """List saved stories checked against the active snapshot."""
        return list_stories(root, active.current()[0])

    def story_read(id: str) -> Row:
        """Read and check a saved story against the active snapshot."""
        return read_story(root, active.current()[0], id)

    def story_save(spec: Row) -> Row:
        """Save a story candidate and return its checked playback."""
        return save_story(root, active.current()[0], spec)

    for operation in (stories, story_read, story_save):
        server.tool(operation)


def _contract_tools(server: FastMCP, root: Path) -> None:
    from .cli.core_contract import AUTHORIZATION, OUTCOME_TABLE

    def contract_revision() -> Row:
        """Read the revision of the marker-6 contract that the next edit must carry."""
        return _contract_revision_call(root)

    def contract_read(component: str = "", include_documents: bool = True) -> Row:
        """Read the marker-6 contract tree and its current revision through the Core reader."""
        return _contract_read_call(root, component, include_documents)

    def contract_edit(expected_revision: str, edit: Row) -> Row:
        """Send one typed edit to the one Contract Writer; the answer is always returned.

        It writes DRAFT intent; authorization is the protected Git review of the revision.
        An edit by an agent authorizes nothing: the answer always says authorized=false.
        outcome applied: the edit succeeded. refused: no Contract content changed (see cause:
        stale, invalid, unsafe, store, exists). could_not_run: the request was not executed.
        failed_after_write and unknown_outcome: a write may or did happen, or the answer was
        lost: read the current revision (contract_revision) before retrying.
        A new Contract starts with op init_contract and expected_revision "none".
        The active snapshot is not refreshed by an edit: call rescan() to verify against the
        updated contract and refresh queries.
        """
        return _contract_edit_call(root, expected_revision, edit)

    contract_edit.__doc__ = (
        contract_edit.__doc__ or ""
    ) + f"\n({AUTHORIZATION}.) {OUTCOME_TABLE}.\n\n{CONTRACT_OPERATIONS}"
    for operation in (contract_revision, contract_read, contract_edit):
        server.tool(operation)


def main() -> None:
    """Bind a trusted snapshot or live verification recipe before the client connects."""
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=False)
    source.add_argument("--snapshot", type=Path)
    source.add_argument("--target", action="store_true")
    source.add_argument("--discovery", action="store_true")
    parser.add_argument("--root", required=True, type=Path)
    parser.add_argument("--config")
    parser.add_argument("--system", action="store_true")
    session = parser.parse_args()
    if session.target and (session.config is not None or session.system):
        parser.error("--target reads the contract tree; omit --config and --system")
    if session.discovery and session.system:
        parser.error("--discovery collects one part; omit --system")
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
        fingerprint: Callable[[], _FingerprintResult] | None
        if session.target:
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
        lease.enter_context(open_snapshot(active.current()[0]))
        query(active.current()[0], root, "overview", {"limit": 1})
        server = FastMCP("ArchKeel Explorer", version=installed_version())
        _query_tools(server, active, root)
        _verdict_tools(server, active, root, fingerprint)
        _story_tools(server, active, root)
        _contract_tools(server, root)
        register_session_diagnostics(
            server,
            active,
            root,
            fingerprint,
            registered_tools=(*EXISTING_MCP_TOOLS, "relationship_review"),
        )
        server.run(transport="stdio")


if __name__ == "__main__":
    main()
