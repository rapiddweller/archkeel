# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Session state, contract-read/edit adapters, and atomic rescan hot-swap for MCP."""

from __future__ import annotations

import dataclasses
import sqlite3
from collections.abc import Callable, Mapping, Sequence
from contextlib import ExitStack
from enum import StrEnum
from functools import partial
from pathlib import Path
from threading import Lock
from typing import Protocol

from .cli.core_explorer_identity import FingerprintResult, snapshot_identity, unpack_fingerprint
from .explorer.snapshot.runs import Run, attach_rescan
from .explorer_comparison import compare_verification
from .explorer_map import MapScopePages
from .explorer_projections import ProjectionCache
from .explorer_queries import Row, query
from .explorer_records import ArtifactKind
from .explorer_startup import SnapshotSession


class _Mode(StrEnum):
    LIVE_PART = "live_part"
    LIVE_SYSTEM = "live_system"
    DISCOVERY = "discovery"
    TARGET = "target"
    PINNED_SNAPSHOT = "pinned_snapshot"


def _freshness_reason(mode: _Mode, can_rescan: bool = True) -> tuple[bool, str]:
    if mode == _Mode.PINNED_SNAPSHOT:
        return False, (
            "This MCP session is pinned to a static snapshot file. Start archkeel-mcp "
            "with --root (and optionally --system or --config) to run fresh verification."
        )
    if not can_rescan:
        return False, "This MCP session has no rescan recipe configured."
    if mode == _Mode.DISCOVERY:
        return False, "Call rescan() to refresh observations only. Discovery has no verdict."
    if mode == _Mode.TARGET:
        return False, (
            "Call rescan() to refresh the target contract projection only. "
            "Start archkeel-mcp without --target for source verification."
        )
    return True, "Call rescan() to verify against the updated contract and refresh queries."


class _Session(Protocol):
    """Session boundary used by MCP tools without exposing mutable session internals."""

    mode: _Mode
    config: str | None
    binary: Path | None
    rescan_lock: Lock

    def unavailable(self) -> dict[str, str] | None: ...

    def current(
        self, expected: str | None = None
    ) -> tuple[Path, MapScopePages, ProjectionCache]: ...

    def comparison(self) -> Row: ...

    def has_rescan_recipe(self) -> bool: ...

    def run_rescan(self) -> tuple[Path, Path]: ...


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
    path, maps, cache = session.current(expected)
    current, digests = unpack_fingerprint(fingerprint)
    # Omit absent parameters but preserve explicitly empty endpoint names.
    data = {key: value for key, value in args.items() if value is not None}
    return query(
        path,
        root,
        operation,
        data,
        current=current,
        digests=digests,
        map_pages=maps,
        verification_cache=cache,
    )


class _ActiveSession(SnapshotSession):
    """Mutable snapshot state for one MCP session, swapped atomically on rescan."""

    def __init__(
        self,
        path: Path | None,
        *,
        mode: _Mode = _Mode.LIVE_PART,
        config: str | None = None,
        binary: Path | None = None,
    ) -> None:
        self.rescan_lock = Lock()
        super().__init__(path)
        self.mode = mode
        self.config = config
        self.binary = binary
        self.map_pages = MapScopePages()
        self.verification_cache = ProjectionCache()
        self.runs: list[Run] = []
        self._publish: Callable[[], tuple[Path, Sequence[Run]]] | None = None

    def current(self, expected: str | None = None) -> tuple[Path, MapScopePages, ProjectionCache]:
        if reason := self.unavailable():
            raise ValueError(reason["message"])
        with self._lock:
            if expected is not None and expected != self.snapshot.stem:
                raise ValueError("snapshot changed; refresh the evidence")
            return self.snapshot, self.map_pages, self.verification_cache

    def comparison(self) -> Row:
        """Compare findings and coverage before and after a rescan of this session.

        A missing finding does not prove a fix. Inspect both stored revisions and coverage.
        """
        with self.rescan_lock:
            path, _, cache = self.current()
            previous = self.runs[-2].path if len(self.runs) >= 2 else None
            return compare_verification(path, previous, cache=cache)

    def has_rescan_recipe(self) -> bool:
        return self.startup is not None or self._publish is not None

    def set_rescan(
        self,
        publish: Callable[[], tuple[Path, Sequence[Run]]],
        initial_runs: Sequence[Run],
    ) -> None:
        with self._lock:
            self.runs = list(initial_runs)
            self._publish = publish

    def run_rescan(self) -> tuple[Path, Path]:
        publish = self._publish
        if publish is None:
            raise ValueError("rescan is not configured")
        previous = self.current()[0]
        new_path, kept_runs = publish()
        with self._lock:
            self.runs = list(kept_runs)
            self.snapshot = new_path
            self.map_pages = MapScopePages()
            self.verification_cache = ProjectionCache()
        return previous, new_path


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
    current, digests = unpack_fingerprint(fingerprint)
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
            "kind": ver_answer.get("kind"),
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
        "kind": kind,
        "authorized": False,
    }


def _rescan_call(
    active: _Session,
    root: Path,
    fingerprint: Callable[[], FingerprintResult] | None,
) -> Row:
    if not active.has_rescan_recipe():
        return {
            "outcome": "refused",
            "cause": _Mode.PINNED_SNAPSHOT if active.mode == _Mode.PINNED_SNAPSHOT else "no_rescan",
            "authorized": False,
            "message": _freshness_reason(active.mode, False)[1],
        }
    if not active.rescan_lock.acquire(blocking=False):
        return {
            "outcome": "busy",
            "authorized": False,
            "message": "A rescan is already running.",
        }
    try:
        return _publish_rescan(active, root, fingerprint)
    finally:
        active.rescan_lock.release()


def _publish_rescan(
    active: _Session, root: Path, fingerprint: Callable[[], FingerprintResult] | None
) -> Row:
    previous = active.current()[0]
    try:
        from .cli.core_frame import CoreError
        from .cli.core_json import CoreRefused
        from .cli.core_target import TargetRefused

        previous, new_path = active.run_rescan()
        _, _, cache = active.current()
        try:
            return _rescan_summary(previous, new_path, root, fingerprint, cache)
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
    from .cli.core_binary import locate_core
    from .cli.core_contract import COULD_NOT_RUN, read_tree, shell_result

    try:
        tree = read_tree(root, locate_core())
        return {
            "revision": tree["revision"],
            "architecture_revision": tree.get("architecture_revision"),
            "authorized": False,
        }
    except Exception as error:  # noqa: BLE001 - a read changes nothing: any failure is could_not_run
        return shell_result(COULD_NOT_RUN, str(error)).as_json() | {
            "revision": None,
            "architecture_revision": None,
        }


def _contract_read_call(root: Path, component: str = "", include_documents: bool = True) -> Row:
    from .cli.core_binary import locate_core
    from .cli.core_contract import RevisionUnavailable, read_tree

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


def _contract_edit_call(root: Path, expected_revision: str, edit: Row, *, hint: str) -> Row:
    from .cli.core_binary import locate_core
    from .cli.core_contract import COULD_NOT_RUN, run_edit, shell_result
    from .cli.core_json import CoreError

    try:
        binary = locate_core()
    except (CoreError, OSError) as error:
        result = shell_result(COULD_NOT_RUN, str(error))
    else:
        result = run_edit(root, binary, expected_revision, dict(edit))
    answer: Row = result.as_json() | {"pinned_snapshot_refreshed": False}
    if result.applied:
        answer["hint"] = hint
    return answer


def _target_session(root: Path, lease: ExitStack) -> _Session:
    from .cli.core_binary import locate_core
    from .cli.core_explorer import prepare_target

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
        return snapshot_identity(active.current()[0], root, config=config)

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
    from .cli.core_arguments import Options
    from .cli.core_binary import locate_core
    from .cli.core_binding import ProjectRoot
    from .cli.core_explorer import prepare_snapshot
    from .cli.core_frame import CoreFrame
    from .cli.core_only import explorer_scan, use_discovery

    project = ProjectRoot.of(root, config)
    binary = locate_core()

    options = Options(config_given=config is not None, system=system, discovery=discovery)
    discovery = use_discovery(project, options)
    options = dataclasses.replace(options, discovery=discovery)

    def scan(target: ProjectRoot) -> tuple[bytes, CoreFrame | Mapping[str, object]]:
        return explorer_scan(options, target, binary)

    active = _ActiveSession(
        None,
        mode=_Mode.DISCOVERY if discovery else _Mode.LIVE_SYSTEM if system else _Mode.LIVE_PART,
        config=project.config,
        binary=binary,
    )

    prepare = partial(prepare_snapshot, project, binary, scan, observed=discovery, system=system)

    def initialize(snapshots: ExitStack) -> None:
        with ExitStack() as initial:
            path, _ = prepare(lease=initial, startup=active)
            query(path, project.path, "overview", {"limit": 1})
            active.snapshot = path
            attach_rescan(active, lambda later: prepare(lease=later), initial)
            snapshots.enter_context(initial.pop_all())

    if background:
        active.start(lease, initialize)
    else:
        initialize(lease)

    def fingerprint() -> FingerprintResult:
        return snapshot_identity(active.current()[0], project.path, binary, config=config)

    return active, project.path, fingerprint
