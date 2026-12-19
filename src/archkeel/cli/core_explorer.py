# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish a verified native report and serve its snapshot on loopback."""

from __future__ import annotations

import json
import sys
import webbrowser
from collections.abc import Callable, Mapping
from contextlib import ExitStack, suppress
from pathlib import Path

from archkeel.explorer.http.instance import claim, forget, new_token, record, stop_running
from archkeel.explorer.http.server import open_server
from archkeel.explorer.publish.prepare import prepare_snapshot, prepare_target
from archkeel.explorer.query.startup import SnapshotSession
from archkeel.explorer.snapshot.runs import attach_rescan
from archkeel.explorer.snapshot.store import (
    SnapshotIdentity,
    open_snapshot,
)

from ..delivery.core_exit import Outcome, envelope, exit_for
from ..exchange.core_binding import ProjectRoot
from ..exchange.core_frame import CoreFrame
from ..exchange.core_json import CoreError
from ..explorer.publish.current_store import check_store_identity
from .core_arguments import Options, OutputMode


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
            lambda later, _, _collect: prepare_target(project.path, later, binary),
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

    def prepare(
        lease: ExitStack, startup: SnapshotSession | None, collect: bool
    ) -> tuple[Path, SnapshotIdentity]:
        return prepare_snapshot(
            project,
            binary,
            scan,
            observed=not verified,
            system=options.system,
            lease=lease,
            startup=startup,
            collect_compiler_facts=collect,
        )

    with ExitStack() as owner, ExitStack() as lease:
        if (reused := reuse_running(options, mode, project, owner)) is not None:
            return reused
        if mode == OutputMode.JSON:
            path, snapshot = prepare(lease, None, False)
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
    prepare: Callable[[ExitStack, SnapshotSession | None, bool], tuple[Path, SnapshotIdentity]],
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

    def collect(stack: ExitStack) -> tuple[Path, SnapshotIdentity]:
        return prepare(stack, None, True)

    def fingerprint_current() -> tuple[SnapshotIdentity, str | None] | None:
        store = check_store_identity(server.snapshot, project.path, binary, cached=True)
        return None if store is None else (store.identity(), store.checked_at)

    def confirm_snapshot() -> None:
        if options.target:
            return
        # Story creation validates freshness uncached so a recent edit cannot slip through the TTL.
        probed = check_store_identity(server.snapshot, project.path, binary)
        if probed is None or probed.identity() != snapshot:
            raise CoreError("the project changed after the Explorer scan; run explore again")

    code = exit_for(Outcome.COMPLETED, None)
    with (
        ExitStack() as later,
        open_server(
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
                attach_rescan(
                    server,
                    lambda stack: prepare(stack, None, False),
                    prepared[1],
                    published,
                    None if options.target else collect,
                )
        url = f"http://127.0.0.1:{server.server_port}/"
        marker = None if token is None else record(project.path, shape, server.server_port, token)
        _announce(options, mode, project, url, path, code, reused=False)
        if path is None:

            def initialize(initial: ExitStack) -> None:
                current, identity = prepare(initial, server.state, False)
                with open_snapshot(current, identity):
                    server.state.snapshot = current
                    attach_rescan(
                        server,
                        lambda stack: prepare(stack, None, False),
                        initial,
                        published,
                        None if options.target else collect,
                    )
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
