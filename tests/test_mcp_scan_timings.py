# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The MCP session shows the core store timings of each store selection (AD-4467, #3039)."""

import asyncio
import json
import stat
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from threading import Event
from typing import Any

import pytest
from mcp_support import client_for, make_repo, python_project, wait_for_snapshot

from archkeel.exchange import native_scan
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_json import CoreError, CoreRefused
from archkeel.exchange.native_scan import exchange
from archkeel.exchange.timings import StoreLayer, StoreSample, read_store_sample
from archkeel.explorer.publish import current_store as publisher
from archkeel.explorer.publish import store_timings
from archkeel.explorer.publish.store_timings import scan_timings, store_selection

_PROTOCOL = "archkeel-core-store-timings-1"
_LAYERS = {
    "startup_check_seconds": {"identity"},
    "base_scan_seconds": {"base_verification", "base_discovery"},
    "code_scan_seconds": {"code"},
}


def _line(**fields: object) -> bytes:
    return json.dumps({"protocol": _PROTOCOL, **fields}).encode() + b"\n"


def test_only_an_interval_line_is_a_sample() -> None:
    line = _line(layer="code", phase="probe_miss", wall_seconds=0.25)
    assert read_store_sample(line) == StoreSample(StoreLayer.CODE, "probe_miss", 0.25)
    breakdown = _line(layer="code", phase="part_collection", collect_seconds=1.0)
    assert read_store_sample(breakdown) is None
    assert read_store_sample(b"archkeel-core: some message\n") is None
    other = json.dumps({"protocol": "archkeel-core-timings-1", "wall_seconds": 1}).encode()
    assert read_store_sample(other) is None
    with pytest.raises(CoreError, match="unknown layer"):
        read_store_sample(_line(layer="studio", phase="x", wall_seconds=1.0))
    with pytest.raises(CoreError, match="finite number"):
        read_store_sample(_line(layer="code", phase="x", wall_seconds=-1.0))


def _fake_core(tmp_path: Path, lines: list[bytes], *, refused: bool = False) -> Path:
    """A core that writes the given standard error lines, then an empty JSON object or exit 2."""
    script = tmp_path / "fake-core"
    body = "".join(f"printf '%s\\n' '{line.decode().strip()}' >&2\n" for line in lines)
    end = "exit 2" if refused else "printf '{}'"
    script.write_text(f"#!/bin/sh\ncat >/dev/null\n{body}{end}\n", encoding="utf-8")
    script.chmod(script.stat().st_mode | stat.S_IXUSR)
    return script


def test_a_refusal_after_a_timing_line_stays_a_typed_refusal(tmp_path: Path) -> None:
    refusal = json.dumps(
        {
            "protocol": "archkeel-core-refusal-1",
            "kind": "unsupported",
            "subject": "collector",
            "reason": "TS5023: Unknown compiler option.",
        }
    ).encode()
    timing = _line(layer="base_discovery", phase="identity_and_probe_miss", wall_seconds=0.02)
    core = _fake_core(tmp_path, [timing, refusal], refused=True)
    with pytest.raises(CoreRefused, match="collector: TS5023"):
        exchange(str(core), "scan", b"{}")


def test_a_nested_selection_joins_and_a_bad_line_hides_the_totals(
    tmp_path: Path,
) -> None:
    root = tmp_path / "repo"
    root.mkdir()
    good = _fake_core(tmp_path, [_line(layer="identity", phase="check_identity", wall_seconds=0.5)])

    def select(binary: Path) -> None:
        with store_selection(root):
            assert scan_timings(root)["running"] is not None
            exchange(str(binary), "check-identity", b"{}")
            with store_selection(root / "."):
                exchange(str(binary), "check-identity", b"{}")
            raise CoreError("the selection failed after the check")

    assert scan_timings(root) == {
        "protocol": _PROTOCOL,
        "clock": "monotonic",
        "unit": "seconds",
        "start": None,
        "running": None,
        "last": None,
    }
    with pytest.raises(CoreError, match="failed after the check"):
        select(good)
    last = scan_timings(root)["last"]
    assert scan_timings(root)["running"] is None
    assert last == {
        "outcome": "failed",
        "startup_check_seconds": 1.0,
        "base_scan_seconds": None,
        "code_scan_seconds": None,
        "samples": [{"layer": "identity", "phase": "check_identity", "seconds": 0.5}] * 2,
        "error": None,
    }

    bad_dir = tmp_path / "bad"
    bad_dir.mkdir()
    bad = _fake_core(
        bad_dir,
        [
            _line(layer="code", phase="probe_miss", wall_seconds=0.5),
            _line(layer="nowhere", phase="x", wall_seconds=1.0),
        ],
    )

    with store_selection(root):
        exchange(str(bad), "scan", b"{}")
    last = scan_timings(root)["last"]
    assert last is not None
    assert last["outcome"] == "finished"
    assert last["code_scan_seconds"] is None
    assert last["error"] == "the core store timing line has an unknown layer"


def _stage_sums(stderr: bytes) -> dict[str, float | None]:
    samples = [json.loads(line) for line in stderr.splitlines() if line.startswith(b"{")]
    intervals = [s for s in samples if s.get("protocol") == _PROTOCOL and "wall_seconds" in s]
    sums: dict[str, float | None] = {}
    for name, layers in _LAYERS.items():
        seconds = [s["wall_seconds"] for s in intervals if s["layer"] in layers]
        sums[name] = sum(seconds) if seconds else None
    return sums


def test_the_session_values_equal_the_lines_of_the_same_core_run(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    python_project(root)
    stderr: list[bytes] = []
    real_exchange, real_read = publisher.exchange, store_timings.read_store_sample

    def spy(binary: str, kind: str, request: bytes, **kwargs: Any) -> tuple[bytes, int]:
        assert json.loads(request)["timings"] is True
        return real_exchange(binary, kind, request, **kwargs)

    def raw(line: bytes) -> StoreSample | None:
        stderr.append(line)
        return real_read(line)

    monkeypatch.setattr(publisher, "exchange", spy)
    monkeypatch.setattr(store_timings, "read_store_sample", raw)
    project = ProjectRoot.of(root, None)
    for cold in (True, False):
        stderr.clear()
        publisher.current_store(
            project, release_core, discovery=True, code_layer=True, cache=tmp_path / "cache"
        )
        last = scan_timings(root)["last"]
        assert last is not None and last["outcome"] == "finished" and last["error"] is None
        expected = _stage_sums(b"".join(stderr))
        assert expected["startup_check_seconds"] is not None
        if cold:
            assert expected["base_scan_seconds"] and expected["code_scan_seconds"]
        else:
            assert expected["base_scan_seconds"] is expected["code_scan_seconds"] is None
        for name, value in expected.items():
            if value is None:
                assert last[name] is None, name
            else:
                # Both sides add the same f64 samples in the same order.
                assert last[name] == pytest.approx(value, abs=1e-9), name


def _timings(info: dict[str, object]) -> dict[str, object]:
    timings = info["scan_timings"]
    assert isinstance(timings, dict) and timings["protocol"] == _PROTOCOL
    return timings


async def _settled(client: Any) -> dict[str, Any]:
    """Ask session_info until no store selection runs and no code index builds, as the bench."""
    async with asyncio.timeout(60):
        while True:
            info = (await client.call_tool("session_info", {})).structured_content
            index = info["code_index"]
            if _timings(info)["running"] is None and (index or {}).get("state") != "building":
                return info
            await asyncio.sleep(0.1)


def test_a_cold_and_a_warm_start_report_the_base_scan(tmp_path: Path, release_core: Path) -> None:
    root = tmp_path / "repo"
    root.mkdir()
    make_repo(root)

    async def start() -> dict[str, object]:
        async with client_for(root, tmp_path / "cache") as client:
            info = await wait_for_snapshot(client, root)
            return _timings(info)

    cold = asyncio.run(start())
    assert cold["running"] is None
    assert cold["start"] == cold["last"]
    last = cold["last"]
    assert isinstance(last, dict) and last["outcome"] == "finished"
    assert last["startup_check_seconds"] > 0
    assert last["base_scan_seconds"] > 0
    assert last["code_scan_seconds"] is None
    assert {s["layer"] for s in last["samples"]} == {"identity", "base_verification"}

    warm = asyncio.run(start())["last"]
    assert isinstance(warm, dict) and warm["outcome"] == "finished"
    assert warm["startup_check_seconds"] > 0
    assert warm["base_scan_seconds"] is warm["code_scan_seconds"] is None


def test_a_code_session_reports_the_code_scan_of_its_first_query(
    tmp_path: Path, release_core: Path
) -> None:
    root = tmp_path / "repo"
    python_project(root)

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache", "--code") as client:
            before = _timings((await client.call_tool("session_info", {})).structured_content)
            assert before["start"] is before["running"] is before["last"] is None
            await client.call_tool("code_search", {"text": "calculate"})
            info = await _settled(client)
            last = _timings(info)["last"]
            assert isinstance(last, dict) and last["outcome"] == "finished"
            # The query checks the inputs before the build, outside its selection.
            assert last["startup_check_seconds"] is None
            assert last["base_scan_seconds"] > 0
            assert last["code_scan_seconds"] > 0
            layers = {s["layer"] for s in last["samples"]}
            assert layers == {"base_discovery", "code"}
            # A code session has no start-up scan.
            assert _timings(info)["start"] is None

    asyncio.run(drive())


def test_the_first_code_query_of_a_default_start_reports_the_code_scan(
    tmp_path: Path, release_core: Path
) -> None:
    root = tmp_path / "repo"
    root.mkdir()
    make_repo(root)

    async def last(client: Any) -> dict[str, Any]:
        info = await _settled(client)
        value = _timings(info)["last"]
        assert isinstance(value, dict) and value["outcome"] == "finished"
        return value

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache") as client:
            start = _timings(await wait_for_snapshot(client, root))["last"]
            assert isinstance(start, dict) and start["code_scan_seconds"] is None
            await client.call_tool("code_search", {"text": "value"})
            first = await last(client)
            info = (await client.call_tool("session_info", {})).structured_content
            # The start-up selection stays, with its Verification Base.
            assert _timings(info)["start"] == start
            assert start["base_scan_seconds"] > 0
            assert {s["layer"] for s in start["samples"]} == {"identity", "base_verification"}
            assert first["startup_check_seconds"] is None
            # The code index reads a Discovery Base, not the Verification Base of the start.
            assert first["base_scan_seconds"] > 0
            assert first["code_scan_seconds"] > 0
            layers = {s["layer"] for s in first["samples"]}
            assert layers == {"base_discovery", "code"}
            await client.call_tool("code_search", {"text": "value", "scope": "calls"})
            assert await last(client) == first

    asyncio.run(drive())


def test_an_observer_that_raises_neither_blocks_nor_fails_the_core_call(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    root.mkdir()
    line = _line(layer="code", phase="probe_miss", wall_seconds=0.5).decode().strip()
    # More lines than a pipe buffer holds: a dead reader would leave the core blocked on its write.
    script = tmp_path / "loud-core"
    script.write_text(
        "#!/bin/sh\ncat >/dev/null\ni=0\nwhile [ $i -lt 3000 ]; do\n"
        f"  printf '%s\\n' '{line}' >&2\n  i=$((i+1))\ndone\nprintf '{{}}'\n",
        encoding="utf-8",
    )
    script.chmod(script.stat().st_mode | stat.S_IXUSR)

    def broken(line: bytes) -> StoreSample | None:
        raise RuntimeError("the timing observer broke")

    monkeypatch.setattr(store_timings, "read_store_sample", broken)
    monkeypatch.setattr(native_scan, "_TIMEOUT_SECONDS", 5)
    with store_selection(root):
        assert exchange(str(script), "scan", b"{}") == (b"{}", 0)
    last = scan_timings(root)["last"]
    assert last is not None and last["outcome"] == "finished"
    assert last["error"] == "the timing observer broke"
    assert last["startup_check_seconds"] is None
    assert last["base_scan_seconds"] is None
    assert last["code_scan_seconds"] is None


def test_a_second_selection_keeps_the_running_one(tmp_path: Path) -> None:
    started, finish = Event(), Event()

    def first() -> None:
        with store_selection(tmp_path):
            started.set()
            assert finish.wait(timeout=60)

    with ThreadPoolExecutor(max_workers=1) as pool:
        running = pool.submit(first)
        assert started.wait(timeout=60)
        with store_selection(tmp_path):
            pass
        # The other selection still runs, so `running` still shows it.
        assert scan_timings(tmp_path)["running"] is not None
        finish.set()
        running.result()
    assert scan_timings(tmp_path)["running"] is None
