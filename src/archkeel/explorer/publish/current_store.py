# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Typed Rust store publication and `check-identity` freshness checks owned by `shell-publish`."""

from __future__ import annotations

import json
import os
import sqlite3
import time
from collections.abc import Callable
from contextlib import ExitStack, closing
from dataclasses import dataclass
from datetime import UTC, datetime
from enum import StrEnum
from pathlib import Path
from threading import Lock
from typing import TypedDict

from ...exchange.core_binary import confirm, locate_core
from ...exchange.core_binding import ProjectRoot
from ...exchange.core_json import CoreError, as_object, as_text
from ...exchange.native_scan import SCAN_PROTOCOL, exchange
from ..query.startup import ScanPhase, SnapshotSession
from ..snapshot.store import SnapshotIdentity, open_snapshot, read_snapshot_context, snapshot_lease

_FRESHNESS_TTL_SECONDS = 2.0
_STORE_RESPONSE_BYTES = 64 << 20
_ALLOW_BUILD = "ARCHKEEL_ALLOW_BUILD"
_ENABLED = "1"
_monotonic: Callable[[], float] = time.monotonic
_utc_now: Callable[[], datetime] = lambda: datetime.now(UTC)


class Issue(TypedDict):
    """One contract issue returned by the Core when refusing a target tree."""

    kind: str
    path: str
    component_id: str | None
    message: str


class TargetRefused(CoreError):
    """The Core refused the contract tree, without a verification verdict."""

    def __init__(self, issues: tuple[Issue, ...]) -> None:
        Exception.__init__(self, "the Core refused the contract tree", issues)

    @property
    def issues(self) -> tuple[Issue, ...]:
        """The issues reported by the Core when refusing the contract tree."""
        value = self.args[1] if len(self.args) > 1 else ()
        return value if isinstance(value, tuple) else ()


class StoreState(StrEnum):
    """Freshness state reported by `archkeel-core check-identity`."""

    FRESH = "fresh"
    STALE = "stale"
    MISSING = "missing"


@dataclass(frozen=True, slots=True)
class CurrentStore:
    """Typed handle to an immutable Rust Base store and optional Code store."""

    base_path: Path
    code_path: Path | None
    evidence_key: str
    decision_key: str
    code_key: str | None
    git_head: str
    dirty: bool
    checked_at: str
    state: StoreState
    config_path: str
    system_mode: bool
    discovery: bool

    def identity(self) -> SnapshotIdentity:
        """Return the legacy-shaped identity tuple derived from `snapshot_meta` keys."""
        return SnapshotIdentity(self.git_head, self.decision_key, self.evidence_key)


@dataclass(frozen=True, slots=True)
class _CachedCheck:
    checked_mono: float
    checked_at: str
    evidence_key: str
    decision_key: str
    code_key: str
    repo_hash: str
    git_head: str
    dirty: bool


_CacheKey = tuple[Path, str, Path, bool, bool, bool]
_CACHE: dict[_CacheKey, _CachedCheck] = {}
_CACHE_LOCK = Lock()


def _utc_iso() -> str:
    return _utc_now().isoformat().replace("+00:00", "Z")


def _build_allowed() -> bool:
    return os.environ.get(_ALLOW_BUILD) == _ENABLED


def _cache_root(root: Path) -> Path:
    default = Path.home() / ".cache"
    cache = (Path(os.environ.get("XDG_CACHE_HOME") or default) / "archkeel" / "explorer").resolve()
    if cache.is_relative_to(root.resolve()):
        raise CoreError("the Explorer cache must be outside the project root")
    return cache


def _cache_key(project: ProjectRoot, binary: Path, discovery: bool, system: bool) -> _CacheKey:
    allow_build = _build_allowed()
    return (
        project.path.resolve(),
        project.config,
        Path(os.path.abspath(binary)),
        discovery,
        system,
        allow_build,
    )


def _call_check_identity(
    project: ProjectRoot,
    binary: Path,
    *,
    discovery: bool,
    system: bool,
    cache_root: Path,
    cached: bool,
    expected_evidence_key: str | None = None,
    expected_decision_key: str | None = None,
    expected_code_key: str | None = None,
) -> tuple[_CachedCheck, StoreState, StoreState]:
    key = _cache_key(project, binary, discovery, system)
    if cached:
        now = _monotonic()
        with _CACHE_LOCK:
            entry = _CACHE.get(key)
            if entry is not None and now - entry.checked_mono < _FRESHNESS_TTL_SECONDS:
                base_ok = (
                    expected_evidence_key is None or entry.evidence_key == expected_evidence_key
                ) and (expected_decision_key is None or entry.decision_key == expected_decision_key)
                code_ok = expected_code_key is None or entry.code_key == expected_code_key
                return (
                    entry,
                    StoreState.FRESH if base_ok else StoreState.STALE,
                    StoreState.FRESH if code_ok else StoreState.STALE,
                )
    req: dict[str, object] = {
        "root": str(project.path.resolve()),
        "config": project.config,
        "config_optional": not (project.path / project.config).exists(),
        "discover_root": project.discover,
        "system": system,
        "discovery": discovery,
        "cache_root": str(cache_root),
    }
    if expected_evidence_key is not None:
        req["expected_evidence_key"] = expected_evidence_key
    if expected_decision_key is not None:
        req["expected_decision_key"] = expected_decision_key
    if expected_code_key is not None:
        req["expected_code_key"] = expected_code_key
    confirm(binary)
    stdout, code = exchange(
        str(binary),
        "check-identity",
        json.dumps(req).encode(),
        max_output_bytes=_STORE_RESPONSE_BYTES,
    )
    if code != 0:
        raise CoreError(f"archkeel-core check-identity failed ({code})")
    data = as_object(json.loads(stdout.decode()), "check-identity response")
    checked_at = _utc_iso()
    entry = _CachedCheck(
        checked_mono=_monotonic(),
        checked_at=checked_at,
        evidence_key=as_text(data["evidence_key"], "evidence_key"),
        decision_key=as_text(data["decision_key"], "decision_key"),
        code_key=as_text(data["code_key"], "code_key"),
        repo_hash=as_text(data["repo_hash"], "repo_hash"),
        git_head=as_text(data["git_head"], "git_head"),
        dirty=bool(data["dirty"]),
    )
    with _CACHE_LOCK:
        _CACHE[key] = entry
    base_probe = data.get("base_store")
    code_probe = data.get("code_store")
    base_status = base_probe.get("status") if isinstance(base_probe, dict) else "missing"
    code_status = code_probe.get("status") if isinstance(code_probe, dict) else "missing"
    base_state = (
        StoreState.FRESH
        if base_status == "hit"
        and data.get("matches_expected_evidence", True) is not False
        and data.get("matches_expected_decision", True) is not False
        else (StoreState.MISSING if base_status == "missing" else StoreState.STALE)
    )
    code_state = (
        StoreState.FRESH
        if code_status == "hit" and data.get("matches_expected_code", True) is not False
        else (StoreState.MISSING if code_status == "missing" else StoreState.STALE)
    )
    return entry, base_state, code_state


def _read_store_meta(store_path: Path) -> tuple[str, str, str, str | None, str, str, bool, bool]:
    with closing(
        sqlite3.connect(store_path.resolve().as_uri() + "?mode=ro&immutable=1", uri=True)
    ) as db:
        row = db.execute(
            "SELECT built_at_head, contract_revision, decision_key, evidence_key, "
            "code_key, config_path, system_mode, artifact_kind "
            "FROM snapshot_meta WHERE complete=1"
        ).fetchone()
    if row is None:
        raise CoreError("incomplete Rust store snapshot")
    return (
        str(row[0] or ""),
        str(row[1] or row[2]),
        str(row[3]),
        None if row[4] is None else str(row[4]),
        str(row[2]),
        str(row[5]),
        bool(row[6]),
        row[7] == "discovery",
    )


def publish_rust_store(
    root: Path,
    binary: Path,
    request: dict[str, object],
    *,
    cache: Path | None = None,
    lease: ExitStack | None = None,
    startup: SnapshotSession | None = None,
) -> tuple[Path, Path | None, SnapshotIdentity]:
    """Run `archkeel-core scan --store` and return `(base_path, code_path, identity)`."""
    store_cache = cache or _cache_root(root)
    if startup is not None:
        startup.phase = ScanPhase.SCAN
    confirm(binary)
    stdout, code = exchange(
        str(binary),
        "scan",
        json.dumps(request).encode(),
        arguments=("--store", str(store_cache)),
        max_output_bytes=_STORE_RESPONSE_BYTES,
    )
    if code != 0:
        raise CoreError(f"archkeel-core scan --store failed ({code})")
    if startup is not None:
        startup.phase = ScanPhase.PUBLISH
    receipt = as_object(json.loads(stdout.decode()), "store publish receipt")
    if receipt.get("status") == "refused":
        raw_issues = receipt.get("issues")
        if not isinstance(raw_issues, list):
            raise CoreError("the Core refused the contract tree without structured issues")
        issues: tuple[Issue, ...] = tuple(
            {
                "kind": as_text(row["kind"], "issue.kind"),
                "path": as_text(row["path"], "issue.path"),
                "component_id": (
                    None
                    if row.get("component_id") is None
                    else as_text(row["component_id"], "issue.component_id")
                ),
                "message": as_text(row["message"], "issue.message"),
            }
            for item in raw_issues
            if (row := as_object(item, "issue")) is not None
        )
        raise TargetRefused(issues)
    base_path = Path(as_text(receipt["store_path"], "store_path"))
    code_entry = receipt.get("code_store")
    code_raw = code_entry.get("store_path") if isinstance(code_entry, dict) else None
    code_path = Path(code_raw) if isinstance(code_raw, str) and code_raw else None
    if lease is not None:
        lease.enter_context(snapshot_lease(base_path))
        if code_path is not None:
            lease.enter_context(snapshot_lease(code_path))
    head, _, ev_key, _, dec_key, _, _, _ = _read_store_meta(base_path)
    return base_path, code_path, SnapshotIdentity(head, dec_key, ev_key)


def current_store(
    project: ProjectRoot,
    binary: Path | None = None,
    *,
    discovery: bool,
    system: bool = False,
    code_layer: bool = False,
    cache: Path | None = None,
    cached: bool = False,
    lease: ExitStack | None = None,
    startup: SnapshotSession | None = None,
) -> CurrentStore:
    """Check tree identity via `check-identity` (2 s TTL) and build via `scan --store` if stale."""
    core = binary or locate_core()
    store_cache = cache or _cache_root(project.path)
    entry, base_state, code_state = _call_check_identity(
        project, core, discovery=discovery, system=system, cache_root=store_cache, cached=cached
    )
    base_path = store_cache / entry.repo_hash / f"{entry.decision_key}.sqlite3"
    code_path = (
        store_cache / entry.repo_hash / f"{entry.evidence_key}--code-{entry.code_key}.sqlite3"
        if code_layer
        else None
    )
    need_build = (
        base_state is not StoreState.FRESH
        or not base_path.is_file()
        or (
            code_layer
            and (code_state is not StoreState.FRESH or code_path is None or not code_path.is_file())
        )
    )
    state = StoreState.FRESH
    if need_build:
        request: dict[str, object] = {
            "protocol": SCAN_PROTOCOL,
            "mode": "discovery" if discovery else "verification",
            "root": str(project.path.resolve()),
            "config": project.config,
            "discover_root": project.discover,
            "explorer": True,
            "topology": True,
            "code_index": code_layer,
        }
        if system:
            request["system"] = True
        if not (project.path / project.config).exists():
            request["config_optional"] = True
        base_path, code_path, _ = publish_rust_store(
            project.path, core, request, cache=store_cache, lease=lease, startup=startup
        )
        state = StoreState.FRESH
        with _CACHE_LOCK:
            _CACHE[_cache_key(project, core, discovery, system)] = _CachedCheck(
                checked_mono=_monotonic(),
                checked_at=_utc_iso(),
                evidence_key=entry.evidence_key,
                decision_key=entry.decision_key,
                code_key=entry.code_key,
                repo_hash=entry.repo_hash,
                git_head=entry.git_head,
                dirty=entry.dirty,
            )
            entry = _CACHE[_cache_key(project, core, discovery, system)]
    elif lease is not None:
        lease.enter_context(snapshot_lease(base_path))
        if code_path is not None:
            lease.enter_context(snapshot_lease(code_path))
    return CurrentStore(
        base_path=base_path,
        code_path=code_path,
        evidence_key=entry.evidence_key,
        decision_key=entry.decision_key,
        code_key=entry.code_key if code_layer else None,
        git_head=entry.git_head,
        dirty=entry.dirty,
        checked_at=entry.checked_at,
        state=state,
        config_path=project.config,
        system_mode=system,
        discovery=discovery,
    )


def check_store_identity(
    snapshot: Path,
    root: Path,
    binary: Path | None = None,
    *,
    config: str | None = None,
    cached: bool = False,
) -> CurrentStore | None:
    """Compare a published Base store against the live tree via `archkeel-core check-identity`."""
    try:
        with open_snapshot(snapshot) as db:
            context = read_snapshot_context(db)
            if context is None:
                return None
            meta = db.execute(
                "SELECT evidence_key, decision_key, code_key FROM snapshot_meta WHERE complete=1"
            ).fetchone()
        if meta is None:
            return None
        recorded_config, discovery, system = context
        if config is not None and config != recorded_config:
            return None
        project = ProjectRoot.of(root, recorded_config)
        core = binary or locate_core()
        cache_root = _cache_root(root)
        entry, base_state, _ = _call_check_identity(
            project,
            core,
            discovery=discovery,
            system=system,
            cache_root=cache_root,
            cached=cached,
            expected_evidence_key=str(meta[0]),
            expected_decision_key=str(meta[1]),
        )
        return CurrentStore(
            base_path=snapshot,
            code_path=None,
            evidence_key=entry.evidence_key,
            decision_key=entry.decision_key,
            code_key=None if meta[2] is None else str(meta[2]),
            git_head=entry.git_head,
            dirty=entry.dirty,
            checked_at=entry.checked_at,
            state=base_state,
            config_path=recorded_config,
            system_mode=system,
            discovery=discovery,
        )
    except (CoreError, OSError, ValueError, sqlite3.Error):
        return None
