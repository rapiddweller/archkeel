# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish a verified native report and serve its snapshot on loopback."""

from __future__ import annotations

import hashlib
import json
import os
import sqlite3
import sys
import uuid
import webbrowser
from collections.abc import Callable, Mapping
from contextlib import ExitStack, suppress
from pathlib import Path

from archkeel.explorer.snapshot.runs import attach_rescan
from archkeel.explorer.snapshot.store import (
    SnapshotIdentity,
    cache_path,
    open_snapshot,
    publish_snapshot,
    repository_writer,
    snapshot_lease,
)
from archkeel.explorer_queries import populate, system_map_edges
from archkeel.explorer_startup import ScanPhase, SnapshotSession

from .core_arguments import Options, OutputMode
from .core_binary import locate_core
from .core_binding import ProjectRoot
from .core_exit import Outcome, envelope, exit_for
from .core_explorer_http import _open_server
from .core_explorer_identity import fingerprint, snapshot_identity
from .core_explorer_instance import claim, forget, new_token, record, stop_running
from .core_explorer_verdict import _verdict_rows as _verdict_rows
from .core_frame import CoreError, CoreFrame
from .core_json import as_object, as_text
from .core_target import enrich_topology_from_contract, publish_target, read_contract

_INPUTS_CHANGED = "The project or the ArchKeel build changed during the scan. Retry."


def _project_gaps(rows: object) -> list[str] | None:
    """Bound the shared coverage summary. The snapshot retains every diagnostic."""
    if not isinstance(rows, list):
        return None
    # Report skipped projects first, then collection failures from any producer.
    reasons = [
        gap["reason"]
        for kind in ("project_gap", "collection_gap")
        for gap in rows
        if isinstance(gap, dict) and gap.get("kind") == kind and isinstance(gap.get("reason"), str)
    ]
    shown = [reason[:300] for reason in reasons[:5]]
    if len(reasons) > 5:
        shown.append(f"{len(reasons) - 5} more project or collection gaps")
    return shown or None


def _publish(
    path: Path,
    project: ProjectRoot,
    binary: Path,
    snapshot: SnapshotIdentity,
    digests: dict[str, str],
    scan: Callable[[ProjectRoot], tuple[bytes, CoreFrame | Mapping[str, object]]],
    *,
    observed: bool,
    code_index: bool = False,
    system: bool = False,
) -> None:
    frame = scan(project)[1]
    if observed:
        if not isinstance(frame, Mapping):
            raise CoreError("the core did not give a Discovery frame")
        document = dict(frame)
        topology: dict[str, object] = {
            "version": 1,
            "components": [],
            "modules": [],
            "edges": [],
            "explorer": document["explorer"],
            "locations": document["locations"],
            "connectors": document.get("connectors", []),
            "coverage": document.get("coverage"),
            "collection_gaps": document.get("collection_gaps"),
            "gaps": _project_gaps(document.get("collection_gaps")),
            "observed_only": True,
            "code_index": code_index,
            "verdict": None,
        }

        def build_discovery(connection: sqlite3.Connection) -> None:
            populate(connection, topology, project.path, file_digests=digests)
            if not code_index:
                connection.execute("CREATE TABLE frame(document TEXT NOT NULL)")
                connection.execute("INSERT INTO frame VALUES (?)", (json.dumps(document),))
            if (
                not code_index
                and fingerprint(project, binary, discovery=True, system=system)[0] != snapshot
            ):
                raise CoreError(_INPUTS_CHANGED)

        publish_snapshot(
            path,
            snapshot,
            build_discovery,
            "UNKNOWN",
            system_edges=None if code_index else system_map_edges,
            config=project.config,
            discovery=True,
            system=system,
        )
        return
    if not isinstance(frame, CoreFrame):
        raise CoreError("the core did not give a Verification frame")
    if frame.topology is None:
        raise CoreError("the core did not give Explorer topology")
    document = dict(frame.document)
    topology = dict(as_object(document["topology"], "frame.topology"))
    topology["explorer"] = document.get("explorer", [])
    topology["locations"] = document.get("locations", {})
    topology["connectors"] = document.get("connectors", [])
    topology["file_sizes"] = document.get("file_sizes")
    topology["coverage"] = document.get("coverage")
    topology["contract_revision"] = document.get("contract_revision")
    if "system" in document:
        system_info = as_object(document["system"], "frame.system")
        rows = system_info.get("interfaces")
        if not isinstance(rows, list):
            raise CoreError("the core frame has invalid system interfaces")
        part_rows = system_info.get("parts")
        if not isinstance(part_rows, list):
            raise CoreError("the core frame has invalid system parts")
        parts = {
            as_text(as_object(part, "system.parts[]")["id"], "system.parts.id")
            for part in part_rows
        }
        topology["system_parts"] = part_rows
        interfaces = []
        for item in rows:
            fields = as_object(item, "system.interfaces[]")
            row = dict(fields)
            source = as_text(row["source"], "system.interfaces.source")
            target = as_text(row["target"], "system.interfaces.target")
            if source in parts and target in parts:
                interfaces.append(row)
        topology["interfaces"] = interfaces
    enrich_topology_from_contract(topology, project.path, binary)
    collect = as_object(as_object(document["self_test"], "self_test")["collect"], "collect")
    contract_files = as_object(collect["contract_files"], "contract_files")
    paths = {module.path for module in frame.topology.modules}
    paths.update(contract_files)
    if any(len(digests.get(path, "")) != 64 for path in paths):
        raise CoreError("some assessed files are outside the Explorer fingerprint")
    coverage = "complete" if frame.topology.complete and not frame.topology.truncated else "UNKNOWN"

    assessed = {*paths, Path(project.config).as_posix()}
    rows = _verdict_rows(frame, document, digests, assessed)

    def build(connection: sqlite3.Connection) -> None:
        display = topology | {
            "verdict": frame.status.value,
            "observed_only": False,
        }
        populate(connection, display, project.path, rows, file_digests=digests)
        connection.execute("CREATE TABLE frame(document TEXT NOT NULL)")
        connection.execute("INSERT INTO frame VALUES (?)", (json.dumps(document),))
        if fingerprint(project, binary, system=system)[0] != snapshot:
            raise CoreError(_INPUTS_CHANGED)

    publish_snapshot(
        path,
        snapshot,
        build,
        coverage,
        system_edges=system_map_edges,
        config=project.config,
        discovery=False,
        system=system,
    )


def _cache_location(root: Path, snapshot: SnapshotIdentity) -> Path:
    default = Path.home() / ".cache"
    cache = (Path(os.environ.get("XDG_CACHE_HOME") or default) / "archkeel" / "explorer").resolve()
    if cache.is_relative_to(root):
        raise CoreError("the Explorer cache must be outside the project root")
    return cache_path(cache, root, snapshot)


def _ensure_snapshot(
    project: ProjectRoot,
    binary: Path,
    snapshot: SnapshotIdentity,
    digests: dict[str, str],
    scan: Callable[[ProjectRoot], tuple[bytes, CoreFrame | Mapping[str, object]]],
    *,
    observed: bool,
    code_cache: Path | None = None,
    system: bool = False,
    lease: ExitStack | None = None,
) -> Path:
    if code_cache is None:
        base = _cache_location(project.path, snapshot)
    else:
        if code_cache.resolve().is_relative_to(project.path):
            raise CoreError("the code index must be outside the project root")
        base = cache_path(code_cache, project.path, snapshot)
    path = base.with_name(f"{base.stem}-{uuid.uuid4().hex}.sqlite3")
    path.parent.parent.mkdir(parents=True, mode=0o700, exist_ok=True)
    if lease is not None:
        lease.enter_context(snapshot_lease(path))
    with repository_writer(path):
        _publish(
            path,
            project,
            binary,
            snapshot,
            digests,
            scan,
            observed=observed,
            code_index=code_cache is not None,
            system=system,
        )
    return path


def prepare_snapshot(
    project: ProjectRoot,
    binary: Path,
    scan: Callable[[ProjectRoot], tuple[bytes, CoreFrame | Mapping[str, object]]],
    *,
    observed: bool,
    code_cache: Path | None = None,
    system: bool = False,
    lease: ExitStack | None = None,
    startup: SnapshotSession | None = None,
) -> tuple[Path, SnapshotIdentity]:
    """Prepare a snapshot and return its path and identity."""

    def collect(target: ProjectRoot) -> tuple[bytes, CoreFrame | Mapping[str, object]]:
        if startup is not None:
            startup.phase = ScanPhase.SCAN
        result = scan(target)
        if startup is not None:
            startup.phase = ScanPhase.PUBLISH
        return result

    snapshot, digests = fingerprint(project, binary, discovery=observed, system=system)
    path = _ensure_snapshot(
        project,
        binary,
        snapshot,
        digests,
        collect,
        observed=observed,
        system=system,
        lease=lease,
        code_cache=code_cache,
    )
    return path, snapshot


def prepare_target(
    root: Path, lease: ExitStack, binary: Path | None = None
) -> tuple[Path, SnapshotIdentity]:
    """Read declared intent and publish it without collecting source."""
    binary = binary or locate_core()
    contract = read_contract(root, binary)
    with binary.open("rb") as stream:
        policy = hashlib.file_digest(stream, "sha256").hexdigest()
    snapshot = SnapshotIdentity(contract.revision.digest, policy, "target")
    base = _cache_location(root, snapshot)
    path = base.with_name(f"{base.stem}-{uuid.uuid4().hex}.sqlite3")
    path.parent.parent.mkdir(parents=True, mode=0o700, exist_ok=True)
    lease.enter_context(snapshot_lease(path))
    with repository_writer(path):
        publish_target(path, root, snapshot, contract)
    return path, snapshot


def launch_target(options: Options, mode: OutputMode, project: ProjectRoot, binary: Path) -> int:
    """Publish a target and serve it through the existing Explorer."""
    with ExitStack() as owner, ExitStack() as lease:
        if (reused := reuse_running(options, mode, project, owner)) is not None:
            return reused
        path, snapshot = prepare_target(project.path, lease, binary)
        return _launch_snapshot(
            options,
            mode,
            project,
            binary,
            (snapshot, lease),
            path,
            lambda later, _: prepare_target(project.path, later, binary),
        )


def launch(
    options: Options,
    mode: OutputMode,
    project: ProjectRoot,
    binary: Path,
    scan: Callable[[ProjectRoot], tuple[bytes, CoreFrame | Mapping[str, object]]],
    verified: bool,
) -> int:
    """Open interactive Studio immediately. JSON callers consume the published path."""

    def prepare(lease: ExitStack, startup: SnapshotSession | None) -> tuple[Path, SnapshotIdentity]:
        return prepare_snapshot(
            project,
            binary,
            scan,
            observed=not verified,
            system=options.system,
            lease=lease,
            startup=startup,
        )

    with ExitStack() as owner, ExitStack() as lease:
        if (reused := reuse_running(options, mode, project, owner)) is not None:
            return reused
        if mode == OutputMode.JSON:
            path, snapshot = prepare(lease, None)
            return _launch_snapshot(
                options, mode, project, binary, (snapshot, lease), path, prepare
            )
        return _launch_snapshot(options, mode, project, binary, None, None, prepare)


def _launch_snapshot(
    options: Options,
    mode: OutputMode,
    project: ProjectRoot,
    binary: Path,
    prepared: tuple[SnapshotIdentity, ExitStack] | None,
    path: Path | None,
    prepare: Callable[[ExitStack, SnapshotSession | None], tuple[Path, SnapshotIdentity]],
) -> int:
    """Serve the snapshot. `rescan` publishes a new one: the one scan path, run again."""
    shape = _shape(options, project)
    # An explicit `--port` Studio is never reused, so it must not own or replace the record.
    token = None if options.port_given else new_token()
    snapshot = prepared[0] if prepared else None

    def published(current: Path, identity: SnapshotIdentity) -> None:
        nonlocal snapshot
        snapshot = identity
        if mode != OutputMode.JSON:
            # A launcher can close its pipe after reading the URL.
            with suppress(BrokenPipeError):
                print(f"Snapshot: {current}", flush=True)

    def fingerprint_current() -> tuple[SnapshotIdentity, dict[str, str]] | None:
        return snapshot_identity(server.snapshot, project.path, binary)

    def confirm_snapshot() -> None:
        if options.target:
            return
        probed = fingerprint_current()
        if probed is None or probed[0] != snapshot:
            raise CoreError("the project changed after the Explorer scan; run explore again")

    code = exit_for(Outcome.COMPLETED, None)
    with (
        ExitStack() as later,
        _open_server(
            path,
            project.path,
            options.port,
            confirm_snapshot,
            None if options.target else fingerprint_current,
            lambda: binary,
            None,
            token,
        ) as server,
    ):
        if path is not None and prepared is not None:
            with open_snapshot(path, snapshot):
                attach_rescan(server, lambda stack: prepare(stack, None), prepared[1], published)
        url = f"http://127.0.0.1:{server.server_port}/"
        marker = None if token is None else record(project.path, shape, server.server_port, token)
        _announce(options, mode, project, url, path, code, reused=False)
        if path is None:

            def initialize(initial: ExitStack) -> None:
                current, identity = prepare(initial, server.state)
                with open_snapshot(current, identity):
                    server.state.snapshot = current
                    attach_rescan(server, lambda stack: prepare(stack, None), initial, published)
                published(current, identity)

            server.state.start(later, initialize, lambda message: print(message, file=sys.stderr))
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass
        finally:
            if marker is not None:
                forget(marker)
    if path is None and server.state.unavailable():
        return exit_for(Outcome.COMMAND_REFUSED, None)
    return code


def _shape(options: Options, project: ProjectRoot) -> str:
    """Mode flags and scan configuration. A running Studio is reused only for the same shape."""
    flags = (
        ("target", options.target),
        ("discovery", options.discovery),
        ("system", options.system),
    )
    names = [name for name, on in flags if on] or ["default"]
    config = "" if options.target else f":{project.config}"
    return "-".join(names) + config


def _announce(
    options: Options,
    mode: OutputMode,
    project: ProjectRoot,
    url: str,
    path: Path | None,
    code: int,
    *,
    reused: bool,
) -> None:
    """Print the Studio URL, then open the browser unless `--no-open` is set."""
    if mode is OutputMode.JSON:
        result = envelope(options.command, Outcome.COMPLETED, None, code) | {
            "url": url,
            "snapshot": None if path is None else str(path),
            "root": str(project.path),
            "reused": reused,
        }
        print(json.dumps(result), flush=True)
    else:
        detail = "Reusing the running Studio" if reused else "Preparing the first snapshot"
        if path is not None:
            detail = f"Snapshot: {path}"
        print(
            f"ArchKeel Explorer: {url} (Ctrl-C to stop)\n{detail}\nRoot: {project.path}", flush=True
        )
    if not options.no_open:
        try:
            webbrowser.open(url)
        except (OSError, webbrowser.Error) as error:
            print(f"Open {url} in your browser: {error}", file=sys.stderr)


def reuse_running(
    options: Options, mode: OutputMode, project: ProjectRoot, owner: ExitStack
) -> int | None:
    """Return the exit code after showing a live Studio for this root, or None to start one.

    An explicit `--port` always starts a server. `--restart` stops the live one first."""
    if options.port_given:
        return None
    shape = _shape(options, project)
    if options.restart:
        stop_running(project.path, shape)
    url = claim(owner, project.path, shape)
    if url is None:
        return None
    code = exit_for(Outcome.COMPLETED, None)
    _announce(options, mode, project, url, None, code, reused=True)
    return code
