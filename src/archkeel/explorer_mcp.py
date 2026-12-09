# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Serve the local Explorer snapshot over MCP stdio."""

import argparse
import json
import sys
from collections.abc import Callable, Mapping
from contextlib import ExitStack
from pathlib import Path
from typing import TYPE_CHECKING

from .cli.core_binary import installed_version
from .cli.core_catalog import rule_catalog
from .cli.core_explorer_identity import snapshot_identity
from .cli.core_help import CONTRACT_OPERATIONS
from .explorer_map import MapScopePages
from .explorer_queries import Row, query
from .explorer_store import SnapshotIdentity, open_snapshot
from .explorer_stories import list_stories, read_story, save_story
from .explorer_verification import VerificationProjectionCache

if TYPE_CHECKING:
    from fastmcp import FastMCP


def _query_tools(server: "FastMCP", path: Path, root: Path) -> None:
    map_pages = MapScopePages()

    def overview(parent: str = "system", cursor: str = "", limit: int = 50) -> Row:
        """Show system parts, verdict and coverage for the pinned scan."""
        return query(path, root, "overview", {"parent": parent, "cursor": cursor, "limit": limit})

    def map(
        parent: str = "system",
        view: str = "components",
        cursor: str = "",
        limit: int = 50,
        focus: str = "",
    ) -> Row:
        """Page the full hierarchy, boundary endpoints and relationships of one scope."""
        return query(
            path,
            root,
            "map",
            {"parent": parent, "view": view, "cursor": cursor, "limit": limit, "focus": focus},
            map_pages=map_pages,
        )

    def children(parent: str = "system", cursor: str = "", limit: int = 50) -> Row:
        """List one page of children in the selected scope."""
        return query(path, root, "children", {"parent": parent, "cursor": cursor, "limit": limit})

    def search(text: str, cursor: str = "", limit: int = 50, parent: str = "") -> Row:
        """Find elements by name, or find modules within a map branch."""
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
        return query(
            path, root, "evidence", {"relation": relation, "limit": limit, "cursor": cursor}
        )

    def source(reference: str, limit: int = 24, start: int | None = None) -> Row:
        """Read a bounded source excerpt at an evidence location."""
        arguments: Row = {"reference": reference, "limit": limit}
        if start is not None:
            arguments["start"] = start
        return query(path, root, "source", arguments)

    def story(id: str) -> Row:
        """Read checked story steps and their coverage."""
        return query(path, root, "story", {"id": id})

    for operation in (overview, map, children, search, relations, evidence, source, story):
        server.tool(operation)


_FingerprintResult = SnapshotIdentity | tuple[SnapshotIdentity, Mapping[str, str]] | None


def _verdict_tools(
    server: "FastMCP",
    path: Path,
    root: Path,
    fingerprint: Callable[[], _FingerprintResult] | None = None,
) -> None:
    verification_cache = VerificationProjectionCache()

    def probe() -> tuple[SnapshotIdentity | None, Mapping[str, str] | None]:
        value = fingerprint() if fingerprint else None
        return value if isinstance(value, tuple) else (value, None)

    def verdict() -> Row:
        """Read the historical contract verdict and its freshness."""
        current, digests = probe()
        return query(path, root, "verdict", {}, current=current, digests=digests)

    def verify() -> Row:
        """Inspect the saved verdict. Run validate for a current verification."""
        current, digests = probe()
        return query(path, root, "verify", {}, current=current, digests=digests)

    def findings(rule: str = "", component: str = "", cursor: str = "", limit: int = 25) -> Row:
        """List one page of violations. Each row has a rule, a subject, a place and a basis."""
        current, digests = probe()
        return query(
            path,
            root,
            "findings",
            {"rule": rule, "component": component, "cursor": cursor, "limit": limit},
            current=current,
            digests=digests,
        )

    def unknowns(kind: str = "", cursor: str = "", limit: int = 25) -> Row:
        """List one page of parts that ArchKeel did not decide. Each row has a reason."""
        current, digests = probe()
        return query(
            path,
            root,
            "unknowns",
            {"kind": kind, "cursor": cursor, "limit": limit},
            current=current,
            digests=digests,
        )

    def windows(component: str = "", cursor: str = "", limit: int = 25) -> Row:
        """List published windows, optionally filtered by component."""
        current, digests = probe()
        return query(
            path,
            root,
            "windows",
            {"component": component, "cursor": cursor, "limit": limit},
            current=current,
            digests=digests,
        )

    def verification(cursor: str = "", limit: int = 25) -> Row:
        """The published verification result: verdict, counts, findings, gaps, premises."""
        current, digests = probe()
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
        """List rule verdicts, their premise IDs and their open window counts."""
        current, digests = probe()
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
        current, _ = probe()
        return query(path, root, "proposals", {}, current=current)

    for operation in (verdict, verify, findings, unknowns, windows, rules, proposals, verification):
        server.tool(operation)
    server.tool(rule_catalog)


def _story_tools(server: "FastMCP", path: Path, root: Path) -> None:
    def stories() -> list[Row]:
        """List saved stories checked against this snapshot."""
        return list_stories(root, path)

    def story_read(id: str) -> Row:
        """Read and check a saved story against this snapshot."""
        return read_story(root, path, id)

    def story_save(spec: Row) -> Row:
        """Save a story candidate and return its checked playback."""
        return save_story(root, path, spec)

    for operation in (stories, story_read, story_save):
        server.tool(operation)


def _contract_tools(server: "FastMCP", root: Path) -> None:
    from .cli.core_binary import locate_core
    from .cli.core_contract import (
        AUTHORIZATION,
        COULD_NOT_RUN,
        OUTCOME_TABLE,
        read_revision,
        run_edit,
        shell_result,
    )
    from .cli.core_json import CoreError

    def contract_revision() -> Row:
        """Read the revision of the marker-6 contract that the next edit must carry."""
        try:
            return {"revision": read_revision(root, locate_core()), "authorized": False}
        except Exception as error:  # noqa: BLE001 - a read changes nothing: any failure is could_not_run
            return shell_result(COULD_NOT_RUN, str(error)).as_json() | {"revision": None}

    def contract_edit(expected_revision: str, edit: Row) -> Row:
        """Send one typed edit to the one Contract Writer; the answer is always returned.

        It writes DRAFT intent; authorization is the protected Git review of the revision.
        An edit by an agent authorizes nothing: the answer always says authorized=false.
        outcome applied: the edit succeeded. refused: no Contract content changed (see cause:
        stale, invalid, unsafe, store, exists). could_not_run: the request was not executed.
        failed_after_write and unknown_outcome: a write may or did happen, or the answer was
        lost: read the current revision (contract_revision) before retrying.
        A new Contract starts with the edit init_contract and expected_revision none.
        The pinned snapshot of this server is not refreshed by an edit: restart it to see it.
        """
        try:
            binary = locate_core()
        except (CoreError, OSError) as error:
            result = shell_result(COULD_NOT_RUN, str(error))
        else:
            result = run_edit(root, binary, expected_revision, dict(edit))
        return result.as_json() | {"pinned_snapshot_refreshed": False}

    contract_edit.__doc__ = (
        contract_edit.__doc__ or ""
    ) + f"\n({AUTHORIZATION}.) {OUTCOME_TABLE}.\n\n{CONTRACT_OPERATIONS}"
    for operation in (contract_revision, contract_edit):
        server.tool(operation)


def main() -> None:
    """Bind a trusted snapshot and repository before the client connects."""
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--snapshot", type=Path)
    source.add_argument("--target", action="store_true")
    parser.add_argument("--root", required=True, type=Path)
    parser.add_argument("--config")
    session = parser.parse_args()
    if session.target and session.config is not None:
        parser.error("--target reads the contract tree; omit --config")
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
        if session.target:
            from .cli.core_explorer import prepare_target
            from .cli.core_target import TargetRefused

            try:
                path, _ = prepare_target(root, lease)
            except TargetRefused as error:
                print(json.dumps({"issues": error.issues}), file=sys.stderr)
                raise SystemExit(2) from error
        else:
            path = session.snapshot.resolve(strict=True)
        lease.enter_context(open_snapshot(path))
        query(path, root, "overview", {"limit": 1})
        server = FastMCP("ArchKeel Explorer", version=installed_version())
        _query_tools(server, path, root)
        fingerprint = (
            None if session.target else lambda: snapshot_identity(path, root, config=session.config)
        )
        _verdict_tools(server, path, root, fingerprint)
        _story_tools(server, path, root)
        _contract_tools(server, root)
        server.run(transport="stdio")


if __name__ == "__main__":
    main()
