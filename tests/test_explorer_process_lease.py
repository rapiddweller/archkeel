# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A process keeps the snapshot lease across the launch handoff."""

import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from core_support import HONEST, case_root

_LAUNCH = r"""
import sys
from pathlib import Path
from archkeel.cli import core_explorer
from archkeel.exchange import scan as scan_request
from archkeel.cli.commands import Command
from archkeel.cli.core_arguments import Options, OutputMode
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.http.server import _ExplorerServer
root, binary, mode = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3]
project = ProjectRoot.of(root, None)
original = core_explorer._launch_snapshot
_ExplorerServer.serve_forever = lambda self: None
def scan(target):
    return scan_request.exchange_scan(
        scan_request.ScanOptions(topology=True, explorer=True), target, binary, []
    )
def pause(options, output, project, binary, identity, path, rescan):
    print('READY ' + str(path), flush=True)
    assert sys.stdin.readline().strip() == 'continue'
    if mode == 'exception':
        raise RuntimeError('injected handoff failure')
    return original(options, output, project, binary, identity, path, rescan)
core_explorer._launch_snapshot = pause
try:
    code = core_explorer.launch(
        Options(command=Command.EXPLORE, no_open=True, port=0), OutputMode.JSON,
        project, binary, scan, True
    )
    print('DONE ' + str(code), flush=True)
except RuntimeError as error:
    assert str(error) == 'injected handoff failure'
    print('EXCEPTION released', flush=True)
"""

_COMPETE = r"""
import sqlite3, sys
from pathlib import Path
sys.path.insert(0, sys.argv[3])
from archkeel.explorer.snapshot.store import SnapshotIdentity, cache_path
from store_fixture import publish_snapshot
path = Path(sys.argv[1])
cache = path.parent.parent
cap = sum(p.stat().st_size for p in cache.rglob('*') if p.is_file() and not p.name.startswith('.'))
identity = SnapshotIdentity('other', 'other', 'other')
other = cache_path(cache, Path(sys.argv[2]), identity)
def build(db):
    db.execute('CREATE TABLE control(value TEXT)')
try:
    publish_snapshot(other, identity, build, 'complete', max_bytes=cap)
except (ValueError, sqlite3.OperationalError):
    assert path.is_file() and not other.exists()
    print('COMPETITOR FAILS CLOSED')
else:
    raise AssertionError('competitor unexpectedly published')
"""

_EXCLUSIVE = r"""
import sys
from pathlib import Path
from archkeel.explorer.snapshot.store import _lease, _lock
with _lock(_lease(Path(sys.argv[1])), exclusive=True, timeout=1):
    print('LEASE RELEASED')
"""


@pytest.mark.parametrize("mode", ["normal", "exception"])
@pytest.mark.usefixtures("studio_assets")
def test_process_holds_lease_until_launch_finishes(
    release_core: Path, tmp_path: Path, mode: str
) -> None:
    env = os.environ | {"XDG_CACHE_HOME": str(tmp_path)}
    with case_root(HONEST) as root:
        process = subprocess.Popen(
            [sys.executable, "-u", "-c", _LAUNCH, str(root), str(release_core), mode],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            env=env,
        )
        assert process.stdin is not None and process.stdout is not None
        try:
            with ThreadPoolExecutor(1) as pool:
                ready = pool.submit(process.stdout.readline).result(timeout=30).strip()
            assert ready.startswith("READY "), ready
            path = Path(ready.removeprefix("READY "))
            rival = subprocess.run(
                [
                    sys.executable,
                    "-c",
                    _COMPETE,
                    str(path),
                    str(tmp_path / "other"),
                    str(Path(__file__).resolve().parent),
                ],
                text=True,
                capture_output=True,
                timeout=20,
                env=env,
            )
            assert rival.returncode == 0, rival.stderr
            assert "COMPETITOR FAILS CLOSED" in rival.stdout
            process.stdin.write("continue\n")
            process.stdin.flush()
            output, error = process.communicate(timeout=30)
            assert process.returncode == 0, error
            assert ("DONE 0" if mode == "normal" else "EXCEPTION released") in output
            released = subprocess.run(
                [sys.executable, "-c", _EXCLUSIVE, str(path)],
                text=True,
                capture_output=True,
                timeout=10,
                env=env,
            )
            assert released.returncode == 0 and "LEASE RELEASED" in released.stdout
        finally:
            if process.poll() is None:
                process.kill()
                process.wait(timeout=10)
