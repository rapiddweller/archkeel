# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Session state, contract-read/edit adapters, and atomic rescan hot-swap for MCP."""

from __future__ import annotations

import sqlite3
from collections.abc import Callable
from contextlib import AbstractContextManager, ExitStack
from enum import StrEnum
from functools import partial
from pathlib import Path
from typing import Protocol

from ..publish.current_store import check_store_identity
from ..query.dispatch import query
from ..query.projections import ProjectionCache
from ..query.startup import Generation, SnapshotSession
from ..records.locations import Row
from ..records.rows import ArtifactKind
from ..snapshot.core_explorer_identity import (
    FingerprintResult,
    unpack_fingerprint,
)
from ..snapshot.runs import attach_rescan
from ..snapshot.store import SnapshotIdentity

_RESCAN = "rescan"


class _Mode(StrEnum):
    LIVE_PART = "live_part"
    LIVE_SYSTEM = "live_system"
    DISCOVERY = "discovery"
    TARGET = "target"
    PINNED_SNAPSHOT = "pinned_snapshot"


def _freshness_reason(mode: _Mode, can_rescan: bool = True) -> tuple[bool, str]:
    if mode == _Mode.PINNED_SNAPSHOT:
        return False, (
            "This MCP session is pinned to a static snapshot file. Start archkeel mcp "
            "with --root (and optionally --system or --config) to run fresh verification."
        )
    if not can_rescan:
        return False, "This MCP session has no rescan recipe configured."
    if mode == _Mode.DISCOVERY:
        return False, (
            "Call rescan() to verify the contract that now exists. Without a contract, or in a "
            "session with --discovery, it refreshes observations only."
        )
    if mode == _Mode.TARGET:
        return False, (
            "Call rescan() to refresh the target contract projection only. "
            "Start archkeel mcp without --target for source verification."
        )
    return True, "Call rescan() to verify against the updated contract and refresh queries."


class _Session(Protocol):
    """Session boundary used by MCP tools without exposing mutable session internals."""

    mode: _Mode
    config: str | None
    binary: Path | None
    verifies: bool
    reasons: dict[Path, str]

    def unavailable(self) -> dict[str, str] | None: ...

    def first_scan_failed(self) -> bool: ...

    def retry_first_scan(self) -> None: ...

    def current(self, expected: str | None = None) -> Generation: ...

    def comparison(
        self, group: str | None = None, cursor: str = "", limit: int | None = None
    ) -> Row: ...

    def explain(self, path: Path, operation: str, answer: Row) -> Row: ...

    def has_rescan_recipe(self) -> bool: ...

    def rescan_turn(self) -> AbstractContextManager[bool]: ...

    def run_rescan(self, *, collect_compiler_facts: bool = False) -> Path: ...


def read_session_page(
    session: _Session,
    root: Path,
    fingerprint: Callable[[], FingerprintResult] | None,
    operation: str,
    *,
    expected: str | None = None,
    **args: object,
) -> Row:
    """Read one page from the currently selected snapshot and its session caches."""
    generation = session.current(expected)
    # Omit absent parameters but preserve explicitly empty endpoint names.
    data = {key: value for key, value in args.items() if value is not None}
    answer = query(
        generation.path,
        root,
        operation,
        data,
        fingerprint=fingerprint,
        map_pages=generation.maps,
        verification_cache=generation.cache,
    )
    return session.explain(generation.path, operation, answer)


class _ActiveSession(SnapshotSession):
    """Mutable snapshot state for one MCP session, swapped atomically on rescan."""

    def __init__(
        self,
        path: Path | None,
        *,
        mode: _Mode = _Mode.LIVE_PART,
        config: str | None = None,
        binary: Path | None = None,
        verifies: bool | None = None,
        reasons: dict[Path, str] | None = None,
    ) -> None:
        super().__init__(path, reasons)
        self.mode = mode
        # A session that opens in Discovery can verify later, after a contract is written.
        live = mode in (_Mode.LIVE_PART, _Mode.LIVE_SYSTEM)
        self.verifies = live if verifies is None else verifies
        self.config = config
        self.binary = binary

    def has_rescan_recipe(self) -> bool:
        return self.started() or self.can_rescan()


def _session_of(source: Path | _Session) -> _Session:
    return (
        _ActiveSession(source, mode=_Mode.PINNED_SNAPSHOT) if isinstance(source, Path) else source
    )


def _snapshot_metadata(path: Path, root: Path) -> tuple[ArtifactKind, Row]:
    overview = query(path, root, "overview", {"limit": 1})
    artifact, identity = overview.get("artifact"), overview.get("identity")
    kind = artifact.get("kind") if isinstance(artifact, dict) else None
    if not isinstance(kind, ArtifactKind) or not isinstance(identity, dict):
        raise ValueError("The snapshot has no valid artifact kind or identity.")
    return kind, identity


def _rescan_summary(
    previous: Path,
    current_path: Path,
    root: Path,
    fingerprint: Callable[[], FingerprintResult] | None,
    cache: ProjectionCache,
) -> Row:
    current, digests, checked_at = unpack_fingerprint(fingerprint, include_checked_at=True)
    checked = {"freshness_checked_at": checked_at} if checked_at is not None else {}
    verdict_row = query(current_path, root, "verdict", {}, current=current, digests=digests)
    ver_answer = query(
        current_path,
        root,
        "verification",
        {"limit": 1},
        current=current,
        digests=digests,
        verification_cache=cache,
    )
    published = ver_answer.get("verification")
    if isinstance(published, dict):
        raw_rev = published.get("revision")
        rev: dict[str, object] = raw_rev if isinstance(raw_rev, dict) else {}
        return {
            "outcome": "completed",
            "snapshot": current_path.stem,
            "previous_snapshot": previous.stem,
            "git_head": rev.get("git_head"),
            "contract_revision": rev.get("contract_revision"),
            "contract_digest": verdict_row.get("contract_digest"),
            "status": published.get("status"),
            "counts": published.get("counts"),
            "declared_rules_count": published.get("declared_rules_count"),
            "builtin_checks_count": published.get("builtin_checks_count"),
            "evaluated_rules_count": published.get("evaluated_rules_count"),
            "findings_count": published.get("findings_count"),
            "gaps_count": published.get("gaps_count"),
            "freshness": ver_answer.get("freshness"),
            **checked,
            "kind": ver_answer.get("kind"),
            "contract_state": ver_answer.get("contract_state"),
            "authorized": False,
        }
    kind, ident = _snapshot_metadata(current_path, root)
    return {
        "outcome": "completed",
        "snapshot": current_path.stem,
        "previous_snapshot": previous.stem,
        "git_head": ident.get("git_head"),
        "contract_revision": ident.get("contract_revision"),
        "contract_digest": ident.get("contract_digest"),
        "status": verdict_row.get("status"),
        "counts": None,
        "declared_rules_count": None,
        "builtin_checks_count": None,
        "evaluated_rules_count": None,
        "findings_count": None,
        "gaps_count": None,
        "freshness": ver_answer.get("freshness"),
        **checked,
        "kind": kind,
        "authorized": False,
    }


def blocked(active: _Session, tool: str) -> str | None:
    """Say why `tool` cannot run yet. After a failed first scan, rescan reads the project again."""
    if tool == _RESCAN:
        active.retry_first_scan()
    reason = active.unavailable()
    if reason is None:
        return None
    retry = ". Correct the cause, then call rescan again." if active.first_scan_failed() else ""
    return reason["message"] + retry


def rescan_tools(
    active: _Session, root: Path, fingerprint: Callable[[], FingerprintResult] | None
) -> tuple[Callable[[], Row], ...]:
    """Only a session that can verify can request compiler evidence."""

    def rescan() -> Row:
        return _rescan_call(active, root, fingerprint)

    def collect_compiler_facts() -> Row:
        """Request compiler facts for this project. Cargo can run build scripts."""
        return _rescan_call(active, root, fingerprint, collect_compiler_facts=True)

    rescan.__doc__ = _freshness_reason(active.mode, active.has_rescan_recipe())[1]
    if active.verifies and active.has_rescan_recipe():
        return rescan, collect_compiler_facts
    return (rescan,)


def _rescan_call(
    active: _Session,
    root: Path,
    fingerprint: Callable[[], FingerprintResult] | None,
    *,
    collect_compiler_facts: bool = False,
) -> Row:
    if not active.has_rescan_recipe():
        return {
            "outcome": "refused",
            "cause": _Mode.PINNED_SNAPSHOT if active.mode == _Mode.PINNED_SNAPSHOT else "no_rescan",
            "authorized": False,
            "message": _freshness_reason(active.mode, False)[1],
        }
    with active.rescan_turn() as free:
        if not free:
            return {
                "outcome": "busy",
                "authorized": False,
                "message": "A rescan is already running.",
            }
        return _publish_rescan(active, root, fingerprint, collect_compiler_facts)


def _publish_rescan(
    active: _Session,
    root: Path,
    fingerprint: Callable[[], FingerprintResult] | None,
    collect_compiler_facts: bool,
) -> Row:
    previous = active.current().path
    try:
        from ...exchange.core_json import CoreError, CoreRefused
        from ..publish.target_refusal import TargetRefused

        new_path = active.run_rescan(collect_compiler_facts=collect_compiler_facts)
        cache = active.current().cache
        try:
            summary = _rescan_summary(previous, new_path, root, fingerprint, cache)
            reason = active.reasons.get(new_path)
            return summary if reason is None else summary | {"reason": reason}
        except (CoreError, OSError, ValueError, sqlite3.Error) as error:
            return {
                "outcome": "failed",
                "snapshot": new_path.stem,
                "previous_snapshot": previous.stem,
                "authorized": False,
                "message": f"Snapshot published, but its summary is unavailable: {error}",
            }
    except TargetRefused as error:
        return {
            "outcome": "refused",
            "snapshot": previous.stem,
            "issues": error.issues,
            "authorized": False,
            "message": str(error),
        }
    except CoreRefused as error:
        return {
            "outcome": "refused",
            "snapshot": previous.stem,
            "authorized": False,
            "message": str(error),
        }
    except (CoreError, OSError, ValueError, sqlite3.Error) as error:
        return {
            "outcome": "failed",
            "snapshot": previous.stem,
            "authorized": False,
            "message": str(error),
        }


def _contract_revision_call(root: Path) -> Row:
    from ...exchange.core_binary import locate_core
    from ...exchange.core_contract import could_not_run, read_tree

    try:
        tree = read_tree(root, locate_core())
        return {
            "revision": tree["revision"],
            "architecture_revision": tree.get("architecture_revision"),
            "authorized": False,
        }
    except Exception as error:  # noqa: BLE001 - a read changes nothing: any failure is could_not_run
        return could_not_run(str(error)).as_json() | {
            "revision": None,
            "architecture_revision": None,
        }


def _contract_read_call(root: Path, component: str = "", include_documents: bool = True) -> Row:
    from ...exchange.core_binary import locate_core
    from ...exchange.core_contract import RevisionUnavailable, read_tree

    try:
        tree = read_tree(root, locate_core())
    except RevisionUnavailable as error:
        return {
            "outcome": "refused",
            "revision": None,
            "architecture_revision": None,
            "authorized": False,
            "issues": list(error.issues),
            "message": str(error),
        }
    except Exception as error:  # noqa: BLE001 - a read changes nothing: any failure is could_not_run
        return {
            "outcome": "could_not_run",
            "revision": None,
            "architecture_revision": None,
            "authorized": False,
            "issues": [],
            "message": str(error),
        }
    raw_docs = tree.get("documents")
    documents: Row = dict(raw_docs) if isinstance(raw_docs, dict) else {}
    if component:
        documents = {
            file: doc
            for file, doc in documents.items()
            if isinstance(doc, dict) and doc.get("id") == component
        }
        if not documents:
            return {
                "outcome": "not_found",
                "revision": tree["revision"],
                "architecture_revision": tree.get("architecture_revision"),
                "authorized": False,
                "issues": tree.get("issues", []),
                "documents": {} if include_documents else None,
                "message": f"No contract component with id {component!r}.",
            }
    return {
        "outcome": "ok",
        "revision": tree["revision"],
        "architecture_revision": tree.get("architecture_revision"),
        "authorized": False,
        "issues": tree.get("issues", []),
        "documents": documents if include_documents else None,
    }


def _target_session(root: Path, lease: ExitStack) -> _Session:
    from ...exchange.core_binary import locate_core
    from ..publish.prepare import prepare_target

    binary = locate_core()
    initial = lease.enter_context(ExitStack())
    path, _ = prepare_target(root, initial, binary)
    active = _ActiveSession(path, mode=_Mode.TARGET, binary=binary)
    attach_rescan(active, lambda later: prepare_target(root, later, binary), initial)
    return active


def _pinned_session(
    snapshot: Path,
    root: Path,
    config: str | None,
) -> tuple[_Session, Callable[[], FingerprintResult]]:
    active = _ActiveSession(snapshot, mode=_Mode.PINNED_SNAPSHOT, config=config)

    def pinned_fingerprint() -> FingerprintResult:
        store = check_store_identity(
            active.current().path,
            root,
            config=config,
        )
        return None if store is None else (store.identity(), store.checked_at)

    return active, pinned_fingerprint


def _live_session(
    root: Path,
    config: str | None,
    system: bool,
    lease: ExitStack,
    discovery: bool = False,
    *,
    background: bool = False,
) -> tuple[_Session, Path, Callable[[], FingerprintResult]]:
    from ...exchange.core_binary import locate_core
    from ...exchange.core_binding import ProjectRoot
    from ...exchange.scan import ScanOptions, discovery_reason
    from ..publish.prepare import prepare_live

    project = ProjectRoot.of(root, config)
    binary = locate_core()
    options = ScanOptions(config_given=config is not None, system=system, discovery=discovery)
    verified = _Mode.LIVE_SYSTEM if system else _Mode.LIVE_PART
    reasons: dict[Path, str] = {}
    active = _ActiveSession(
        None,
        reasons=reasons,
        mode=_Mode.DISCOVERY if discovery_reason(project, options) else verified,
        config=project.config,
        binary=binary,
        verifies=not discovery,
    )

    def prepare(
        later: ExitStack, *, startup: SnapshotSession | None = None, collect: bool = False
    ) -> tuple[Path, SnapshotIdentity]:
        path, identity = prepare_live(
            project,
            binary,
            options,
            reasons,
            lease=later,
            startup=startup,
            collect_compiler_facts=collect,
        )
        active.mode = _Mode.DISCOVERY if path in reasons else verified
        return path, identity

    def initialize(snapshots: ExitStack) -> None:
        with ExitStack() as initial:
            path, _ = prepare(initial, startup=active)
            query(path, project.path, "overview", {"limit": 1})
            active.snapshot = path
            collect = None if discovery else partial(prepare, collect=True)
            attach_rescan(active, prepare, initial, collect=collect)
            snapshots.enter_context(initial.pop_all())

    if background:
        active.start(lease, initialize)
    else:
        initialize(lease)

    def fingerprint() -> FingerprintResult:
        store = check_store_identity(
            active.current().path,
            project.path,
            binary,
            config=config,
        )
        return None if store is None else (store.identity(), store.checked_at)

    return active, project.path, fingerprint
