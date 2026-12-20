# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2380: the shell stops the core after a silence, not after a fixed total time."""

from __future__ import annotations

import os
import sys
import time
from pathlib import Path

import pytest

from archkeel.exchange import native_scan
from archkeel.exchange import scan as scan_request
from archkeel.exchange.core_json import CoreError


def _core(tmp_path: Path, body: str) -> str:
    binary = tmp_path / "core"
    binary.write_text(f"#!{sys.executable}\nimport sys, time\nsys.stdin.read()\n{body}")
    binary.chmod(0o755)
    return str(binary)


def test_a_core_that_beats_outlives_the_silence_limit(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(native_scan, "_TIMEOUT_SECONDS", 0.4)
    body = (
        "for _ in range(8):\n"
        "    sys.stderr.write('archkeel-core-heartbeat\\n'); sys.stderr.flush(); time.sleep(0.1)\n"
        "sys.stdout.write('frame')\n"
    )
    sink: list[bytes] = []
    out, code = native_scan.exchange(_core(tmp_path, body), "scan", b"{}", sink)
    assert (out, code) == (b"frame", 0)
    assert sink == [b""]  # the heartbeat lines are no standard error text


def test_a_silent_core_is_stopped_after_the_silence_limit(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(native_scan, "_TIMEOUT_SECONDS", 0.3)
    with pytest.raises(CoreError, match="silence"):
        native_scan.exchange(_core(tmp_path, "time.sleep(60)\n"), "scan", b"{}")


def test_a_core_that_moves_once_and_hangs_is_stopped_after_the_silence_limit(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(native_scan, "_TIMEOUT_SECONDS", 0.3)
    body = "sys.stderr.write('archkeel-core-heartbeat\\n'); sys.stderr.flush(); time.sleep(60)\n"
    with pytest.raises(CoreError, match="silence"):
        native_scan.exchange(_core(tmp_path, body), "scan", b"{}")


@pytest.mark.skipif(sys.platform == "win32", reason="POSIX process groups")
def test_timeout_stops_the_core_child(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(native_scan, "_TIMEOUT_SECONDS", 0.5)
    pid_file = tmp_path / "child.pid"
    body = (
        "import subprocess\n"
        f"child = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)'])\n"
        f"open({str(pid_file)!r}, 'w').write(str(child.pid))\n"
        "child.wait()\n"
    )
    with pytest.raises(CoreError, match="silence"):
        native_scan.exchange(_core(tmp_path, body), "scan", b"{}")
    pid = int(pid_file.read_text())
    for _ in range(50):
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return
        time.sleep(0.1)
    os.kill(pid, 9)
    pytest.fail("the child survived the core timeout")


def test_a_refusal_keeps_its_message_beside_heartbeats(tmp_path: Path) -> None:
    body = "sys.stderr.write('archkeel-core-heartbeat\\nno\\n'); sys.exit(2)\n"
    with pytest.raises(CoreError, match="refused the request.*no"):
        native_scan.exchange(_core(tmp_path, body), "scan", b"{}")


def test_an_oversized_response_stops_a_writer(tmp_path: Path) -> None:
    body = "while True:\n    sys.stdout.buffer.write(b'x' * 65536); sys.stdout.flush()\n"
    with pytest.raises(CoreError, match="output byte limit"):
        native_scan.exchange(_core(tmp_path, body), "scan", b"{}", max_output_bytes=1024)


@pytest.mark.parametrize("target", [False, True])
def test_partial_oversized_response_with_heartbeats_is_stopped(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, target: bool
) -> None:
    from contextlib import ExitStack

    from archkeel.cli import core_only
    from archkeel.explorer.publish import current_store
    from archkeel.explorer.publish.prepare import prepare_target

    pid_file = tmp_path / "pid"
    body = (
        "import os\n"
        f"open({str(pid_file)!r}, 'w').write(str(os.getpid()))\n"
        "sys.stdout.buffer.write(b'x' * 1025); sys.stdout.flush()\n"
        "while True:\n"
        "    sys.stderr.write('archkeel-core-heartbeat\\n'); sys.stderr.flush(); time.sleep(0.05)\n"
    )
    binary = Path(_core(tmp_path, body))
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path.parent / f"cache-{tmp_path.name}"))
    monkeypatch.setattr(native_scan, "_CEILING_SECONDS", 5)
    monkeypatch.setattr(scan_request, "SCAN_RESPONSE_BYTES", 1024)
    monkeypatch.setattr(current_store, "_STORE_RESPONSE_BYTES", 1024)
    monkeypatch.setattr(scan_request, "confirm", lambda binary: None)
    monkeypatch.setattr(current_store, "confirm", lambda binary: None)
    started = time.monotonic()
    try:
        with pytest.raises(CoreError, match="output byte limit"):
            if target:
                with ExitStack() as lease:
                    prepare_target(tmp_path, lease, binary)
            else:
                project = core_only.ProjectRoot.of(tmp_path, None)
                options = scan_request.ScanOptions()
                scan_request.exchange_scan(options, project, binary, [])
        assert time.monotonic() - started < 4
    finally:
        if pid_file.exists():
            pid = int(pid_file.read_text())
            try:
                os.kill(pid, 0)
            except ProcessLookupError:
                pass
            else:
                os.kill(pid, 9)
                pytest.fail("the oversized core survived")


def test_a_response_at_the_byte_limit_is_accepted(tmp_path: Path) -> None:
    binary = _core(tmp_path, "sys.stdout.write('12345')\n")
    assert native_scan.exchange(binary, "scan", b"{}", max_output_bytes=5) == (b"12345", 0)


def test_a_frame_larger_than_the_largest_measured_one_is_accepted(tmp_path: Path) -> None:
    """The self scan of this repository gives 73 MB. The Verification bound must not refuse more."""
    size = 80 << 20
    binary = _core(tmp_path, f"sys.stdout.buffer.write(b'x' * {size})\n")
    out, code = native_scan.exchange(
        binary, "scan", b"{}", max_output_bytes=native_scan.SCAN_RESPONSE_BYTES
    )
    assert (len(out), code) == (size, 0)


def test_a_verification_scan_and_a_target_read_use_the_same_reader(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    from contextlib import ExitStack

    from archkeel.cli import core_only
    from archkeel.explorer.publish import current_store
    from archkeel.explorer.publish.prepare import prepare_target

    seen: list[int | None] = []

    def exchange(*args: object, max_output_bytes: int | None = None, **_: object):
        seen.append(max_output_bytes)
        return b"", 2

    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path.parent / f"cache-reader-{tmp_path.name}"))
    monkeypatch.setattr(scan_request, "exchange", exchange)
    monkeypatch.setattr(current_store, "exchange", exchange)
    monkeypatch.setattr(scan_request, "confirm", lambda binary: None)
    monkeypatch.setattr(current_store, "confirm", lambda binary: None)
    project = core_only.ProjectRoot.of(tmp_path, None)
    options = scan_request.ScanOptions()
    with pytest.raises(CoreError):  # the empty reply is refused after the call
        scan_request.exchange_scan(options, project, tmp_path / "core", [])
    with pytest.raises(CoreError), ExitStack() as lease:
        prepare_target(tmp_path, lease, tmp_path / "core")
    assert seen == [native_scan.SCAN_RESPONSE_BYTES, current_store._STORE_RESPONSE_BYTES]
