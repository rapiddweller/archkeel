# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Typed Rust store publication and `check-identity` freshness checks owned by `shell-publish`."""

from __future__ import annotations

import json
import os
import signal
import sqlite3
from contextlib import ExitStack
from dataclasses import dataclass
from datetime import UTC, datetime
from enum import StrEnum
from pathlib import Path

from ...exchange.core_binary import confirm, locate_core
from ...exchange.core_binding import ProjectRoot
from ...exchange.core_json import CoreError, as_count, as_object, as_text, unique_fields
from ...exchange.native_scan import SCAN_PROTOCOL, exchange
from ..query.startup import ScanPhase, SnapshotSession
from ..snapshot.store import SnapshotIdentity, open_snapshot, read_snapshot_context, snapshot_lease
from .store_timings import store_selection
from .target_refusal import Issue, TargetRefused

_STORE_RESPONSE_BYTES = 64 << 20
# The built store does not belong to the checked inputs.
_INDEX_CHANGED = "sources changed while publishing the code index"


def _utc_now() -> datetime:
    return datetime.now(UTC)


class StoreState(StrEnum):
    """Freshness state reported by `archkeel-core check-identity`."""

    FRESH = "fresh"
    STALE = "stale"
    MISSING = "missing"


@dataclass(frozen=True, slots=True)
class ChangedInputs:
    """The first changed path in repository order and the full count."""

    first_path: str
    count: int


@dataclass(frozen=True, slots=True)
class CodeIdentity:
    """The Base revision and the navigation profile selected by Core."""

    base: SnapshotIdentity
    code_key: str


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

    _changes: ChangedInputs | None = None

    def changed_inputs(self) -> ChangedInputs | None:
        """Return the changes measured against the supplied snapshot, if any."""
        return self._changes

    def identity(self) -> SnapshotIdentity:
        """Return the repository and decision identity measured by Rust."""
        return SnapshotIdentity(self.git_head, self.decision_key, self.evidence_key)


@dataclass(frozen=True, slots=True)
class InputCheck:
    """One `check-identity` result. A query takes it once and passes it to each step (AD-4463)."""

    base_state: StoreState
    code_state: StoreState
    checked_at: str
    evidence_key: str
    decision_key: str
    code_key: str
    base_path: Path
    code_path: Path
    built_at_head: str | None
    git_head: str
    dirty: bool
    changes: ChangedInputs | None

    def identity(self) -> CodeIdentity:
        """Return the checked inputs without the state of a store."""
        base = SnapshotIdentity(self.git_head, self.decision_key, self.evidence_key)
        return CodeIdentity(base, self.code_key)


def _explicit_collection_allowed() -> bool:
    return os.environ.get("ARCHKEEL_ALLOW_BUILD", "1") == "1"


def _cache_root(root: Path) -> Path:
    default = Path.home() / ".cache"
    cache = (Path(os.environ.get("XDG_CACHE_HOME") or default) / "archkeel" / "explorer").resolve()
    if cache.is_relative_to(root.resolve()):
        raise CoreError("the Explorer cache must be outside the project root")
    return cache


def _receipt(stdout: bytes, code: int, command: str) -> dict[str, object]:
    if os.name == "posix" and code == -signal.SIGKILL:
        raise CoreError(
            "The operating system stopped the ArchKeel analysis (signal 9). "
            "Too little free memory is a common cause. Close other programs or use a machine "
            "with more memory, then ask again. You can also read fewer folders: "
            "set `roots` in archkeel.toml. Definitions that you already received stay valid "
            "for that state of the files."
        )
    if code != 0:
        raise CoreError(f"archkeel-core {command} failed ({code})")
    try:
        return as_object(json.loads(stdout.decode(), object_pairs_hook=unique_fields), command)
    except ValueError as exc:
        raise CoreError(f"invalid {command} JSON") from exc


def _required_text(data: dict[str, object], field: str) -> str:
    if not (value := as_text(data.get(field), field)):
        raise CoreError(f"empty {field}")
    return value


def _probe_state(probe: dict[str, object]) -> StoreState:
    status = as_text(probe.get("status"), "probe status")
    if status == "hit":
        return StoreState.FRESH
    if status not in ("missing", "incompatible"):
        raise CoreError(f"unknown store probe status {status!r}")
    return StoreState.MISSING if status == "missing" else StoreState.STALE


def _call_check_identity(
    project: ProjectRoot,
    binary: Path,
    *,
    discovery: bool,
    system: bool,
    cache_root: Path,
    compare_snapshot: Path | None = None,
    allow_build: bool = False,
) -> InputCheck:
    root = project.path.resolve()
    req: dict[str, object] = {
        "root": str(root),
        "config": project.config,
        "config_optional": not (project.path / project.config).exists(),
        "discover_root": project.discover,
        "system": system,
        "discovery": discovery,
        "cache_root": str(cache_root),
        "timings": True,
    }
    if compare_snapshot is not None:
        req["compare_snapshot"] = str(compare_snapshot.resolve())
    confirm(binary)
    # An edit while the core reads the files must not look older than the check.
    checked_at = _utc_now().isoformat().replace("+00:00", "Z")
    stdout, code = exchange(
        str(binary),
        "check-identity",
        json.dumps(req).encode(),
        max_output_bytes=_STORE_RESPONSE_BYTES,
        compiler_facts=allow_build,
    )
    data = _receipt(stdout, code, "check-identity")
    dirty = data.get("dirty")
    if not isinstance(dirty, bool):
        raise CoreError("check-identity dirty must be a boolean")
    base_probe = as_object(data.get("base_store"), "base_store")
    code_probe = as_object(data.get("code_store"), "code_store")
    built = base_probe.get("built_at_head")
    changes = None
    if "changed_inputs" in data:
        summary = as_object(data["changed_inputs"], "changed_inputs")
        first = _required_text(summary, "first_path")
        count = as_count(summary.get("count"), "changed paths")
        if count < 1:
            raise CoreError("invalid changed input summary")
        changes = ChangedInputs(first, count)
    return InputCheck(
        changes=changes,
        base_state=_probe_state(base_probe),
        code_state=_probe_state(code_probe),
        checked_at=checked_at,
        evidence_key=_required_text(data, "evidence_key"),
        decision_key=_required_text(data, "decision_key"),
        code_key=_required_text(data, "code_key"),
        base_path=Path(_required_text(base_probe, "path")),
        code_path=Path(_required_text(code_probe, "path")),
        built_at_head=as_text(built, "built_at_head") if built is not None else None,
        git_head=as_text(data.get("git_head"), "git_head"),
        dirty=dirty,
    )


def publish_rust_store(
    root: Path,
    binary: Path,
    request: dict[str, object],
    *,
    cache: Path | None = None,
    lease: ExitStack | None = None,
    startup: SnapshotSession | None = None,
    allow_build: bool = False,
    probe: InputCheck | None = None,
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
        compiler_facts=allow_build,
    )
    receipt = _receipt(stdout, code, "scan --store")
    if startup is not None:
        startup.phase = ScanPhase.PUBLISH
    if receipt.get("status") == "refused":
        raw_issues = receipt.get("issues")
        if not isinstance(raw_issues, list):
            raise CoreError("the Core refused the contract tree without structured issues")
        issues: tuple[Issue, ...] = tuple(
            {
                "kind": _required_text(row, "kind"),
                "path": as_text(row.get("path"), "issue.path"),
                "component_id": as_text(cid, "issue.component_id")
                if (cid := row.get("component_id")) is not None
                else None,
                "message": _required_text(row, "message"),
            }
            for row in (as_object(item, "issue") for item in raw_issues)
        )
        raise TargetRefused(issues)
    base_path = _published_path(receipt)
    code_path = None
    if request.get("code_index") is True or "code_store" in receipt:
        layer = as_object(receipt.get("code_store"), "code_store")
        code_path = _published_path(layer)
        evidence = _required_text(layer, "evidence_key")
        key = _required_text(layer, "code_key")
        if evidence != _required_text(receipt, "evidence_key") or (
            probe is not None
            and (
                (evidence, key) != (probe.evidence_key, probe.code_key)
                or code_path.name != probe.code_path.name
                or code_path.parent.resolve() != probe.code_path.parent.resolve()
            )
        ):
            raise CoreError(_INDEX_CHANGED)
    return base_path, code_path, _snapshot_identity(base_path, code_path, lease)


def _published_path(receipt: dict[str, object]) -> Path:
    if receipt.get("status") not in ("hit", "built"):
        raise CoreError("invalid store publication status")
    return Path(_required_text(receipt, "store_path"))


def _pin_existing_store(
    path: Path, code_path: Path | None, lease: ExitStack | None
) -> SnapshotIdentity | None:
    """Pin an existing store before checking presence so concurrent eviction cannot race."""
    if not path.is_file() or (code_path is not None and not code_path.is_file()):
        return None
    with ExitStack() as pinned:
        pinned.enter_context(snapshot_lease(path))
        if code_path is not None:
            pinned.enter_context(snapshot_lease(code_path))
        if not path.is_file() or (code_path is not None and not code_path.is_file()):
            return None
        with open_snapshot(path) as db:
            context = read_snapshot_context(db)
        if context is None:
            return None
        if lease is not None:
            lease.enter_context(pinned.pop_all())
        return context.identity


def _snapshot_identity(
    path: Path, code_path: Path | None, lease: ExitStack | None
) -> SnapshotIdentity:
    if lease is not None:
        lease.enter_context(snapshot_lease(path))
        if code_path is not None:
            lease.enter_context(snapshot_lease(code_path))
    with open_snapshot(path) as db:
        context = read_snapshot_context(db)
    if context is None:
        raise CoreError("incomplete Rust store snapshot")
    return context.identity


def probe_identity(
    project: ProjectRoot, binary: Path, *, system: bool, cache: Path | None = None
) -> InputCheck:
    """Measure live inputs and the state of the stores in `cache` without publishing."""
    return _call_check_identity(
        project,
        binary,
        discovery=not system,
        system=system,
        cache_root=cache or _cache_root(project.path),
    )


def current_store(
    project: ProjectRoot,
    binary: Path | None = None,
    *,
    discovery: bool,
    system: bool = False,
    code_layer: bool = False,
    cache: Path | None = None,
    check: InputCheck | None = None,
    lease: ExitStack | None = None,
    startup: SnapshotSession | None = None,
    collect_compiler_facts: bool = False,
    verify_revision: bool = False,
) -> CurrentStore:
    """Select the store of the checked inputs and build it via `scan --store` if it is stale.

    `check` is the check of the running query for the same project, mode and `cache`. Without it,
    this function checks the inputs once."""
    with store_selection(project.path, start=startup is not None):
        if collect_compiler_facts:
            if discovery or code_layer:
                raise CoreError("Compiler facts require a Verification Base scan.")
            if not _explicit_collection_allowed():
                raise CoreError("The operator has disabled compiler facts.")
        core = binary or locate_core()
        store_cache = cache or _cache_root(project.path)
        entry = check or _call_check_identity(
            project,
            core,
            discovery=discovery,
            system=system,
            cache_root=store_cache,
            allow_build=collect_compiler_facts,
        )
        base_state = entry.base_state
        base_path = entry.base_path
        code_path = entry.code_path if code_layer else None
        if verify_revision and entry.built_at_head != entry.git_head:
            base_state = StoreState.STALE
        published: SnapshotIdentity | None = None
        if base_state is StoreState.FRESH and (
            not code_layer or entry.code_state is StoreState.FRESH
        ):
            published = _pin_existing_store(base_path, code_path, lease)
        if published is None:
            request: dict[str, object] = {
                "protocol": SCAN_PROTOCOL,
                "mode": "discovery" if discovery else "verification",
                "root": str(project.path.resolve()),
                "config": project.config,
                "discover_root": project.discover,
                "explorer": True,
                "topology": True,
                "code_index": code_layer,
                "timings": True,
            }
            if system:
                request["system"] = True
            if not (project.path / project.config).exists():
                request["config_optional"] = True
            base_path, code_path, published = publish_rust_store(
                project.path,
                core,
                request,
                cache=store_cache,
                lease=lease,
                startup=startup,
                allow_build=collect_compiler_facts,
                probe=entry,
            )
        # A content cache hit can still carry the HEAD of an earlier evaluation.
        if (published.contract, published.source) != (entry.decision_key, entry.evidence_key) or (
            (verify_revision or base_state is not StoreState.FRESH)
            and published.revision != entry.git_head
        ):
            raise CoreError(
                _INDEX_CHANGED if code_layer else "tree changed during store publication"
            )
        return CurrentStore(
            base_path=base_path,
            code_path=code_path,
            evidence_key=entry.evidence_key,
            decision_key=entry.decision_key,
            code_key=entry.code_key if code_layer else None,
            git_head=published.revision,
            dirty=entry.dirty,
            checked_at=entry.checked_at,
            state=StoreState.FRESH if published.revision == entry.git_head else StoreState.STALE,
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
    describe_changes: bool = False,
) -> CurrentStore | None:
    """Compare a published Base store against the live tree via `archkeel-core check-identity`."""
    try:
        with open_snapshot(snapshot) as db:
            context = read_snapshot_context(db)
            if context is None:
                return None
        if config is not None and config != context.config_path:
            return None
        project = ProjectRoot.of(root, context.config_path)
        core = binary or locate_core()
        cache_root = _cache_root(root)
        entry = _call_check_identity(
            project,
            core,
            discovery=context.discovery,
            system=context.system_mode,
            cache_root=cache_root,
            compare_snapshot=snapshot if describe_changes else None,
        )
        if (
            not context.discovery
            and context.identity.source == entry.evidence_key
            and context.identity.contract != entry.decision_key
            and _explicit_collection_allowed()
        ):
            enabled = _call_check_identity(
                project,
                core,
                discovery=False,
                system=context.system_mode,
                cache_root=cache_root,
                compare_snapshot=snapshot if describe_changes else None,
                allow_build=True,
            )
            if context.identity.contract == enabled.decision_key:
                entry = enabled
        # The supplied snapshot can be a copy outside the probed cache.
        live = SnapshotIdentity(entry.git_head, entry.decision_key, entry.evidence_key)
        return CurrentStore(
            base_path=snapshot,
            _changes=entry.changes,
            code_path=None,
            evidence_key=entry.evidence_key,
            decision_key=entry.decision_key,
            code_key=context.code_key,
            git_head=entry.git_head,
            dirty=entry.dirty,
            checked_at=entry.checked_at,
            state=StoreState.FRESH if context.identity == live else StoreState.STALE,
            config_path=context.config_path,
            system_mode=context.system_mode,
            discovery=context.discovery,
        )
    except (CoreError, OSError, ValueError, sqlite3.Error):
        return None
