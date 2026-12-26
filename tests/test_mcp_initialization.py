# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""MCP startup must answer before the first live snapshot exists."""

import asyncio
import json
import shlex
import sqlite3
import subprocess
import sys
import tomllib
from pathlib import Path
from threading import Event

import fastmcp
import pytest
from mcp_recording import record_server
from mcp_support import make_repo, refused_target
from packaging.requirements import Requirement

from archkeel.cli import main
from archkeel.exchange import core_binary
from archkeel.exchange.core_binary import pip_install_command
from archkeel.explorer.mcp import session as explorer_mcp_session
from archkeel.explorer.mcp.diagnostics import missing_transport
from archkeel.explorer.publish import prepare as publisher
from archkeel.explorer.publish.current_store import publish_rust_store
from archkeel.explorer.query.projections import ProjectionCache


def test_missing_artifact_cannot_inherit_a_verification_kind(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    def incomplete(path, root, operation, args, **kwargs):
        if operation == "overview":
            return {"identity": {}}
        return {"kind": "verification", "verification": None}

    monkeypatch.setattr(explorer_mcp_session, "query", incomplete)
    with pytest.raises(ValueError, match="artifact kind"):
        explorer_mcp_session._rescan_summary(
            tmp_path / "old", tmp_path / "new", tmp_path, None, ProjectionCache()
        )


@pytest.mark.parametrize("fail", [False, True])
def test_initial_scan_gate(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, fail: bool
) -> None:
    root = tmp_path / "repo"
    make_repo(root)
    revision = explorer_mcp_session._contract_revision_call(root)["revision"]
    assert revision
    edit = {
        "expected_revision": revision,
        "edit": {"op": "add_responsibility", "component": "a", "text": "Own the workflow."},
    }
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    started, release, closed = Event(), Event(), Event()
    prepare = publisher._prepare_snapshot

    def slow(*args, lease, **kwargs):
        if not started.is_set():
            lease.callback(closed.set)
            started.set()
            assert release.wait(20)
        return prepare(*args, lease=lease, **kwargs)

    def reject_snapshot(*args, **kwargs):
        raise OSError("test publication failure")

    async def drive(server):
        async with fastmcp.Client(server) as client:
            assert started.wait(5)

            async def info():
                return (await client.call_tool("session_info", {})).structured_content

            async def blocked(state):
                result = await info()
                assert result["scan_state"] == state
                assert result["session_mode"] == "live_part"
                assert result["snapshot_id"] is None
                assert result["fresh_measurement_supported"] is False
                assert result["capabilities"]["code_analysis"] is False
                assert result["capabilities"]["verification_queries"] is False
                assert result["capabilities"]["fresh_verification_rescan"] is False
                assert result["capabilities"]["contract_read"] is False
                assert result["capabilities"]["contract_edit"] is False
                calls = {
                    "code_search": {"text": "value"},
                    "contract_read": {"include_documents": False},
                    "contract_revision": {},
                    "contract_edit": edit,
                    "overview": {},
                    "verification": {},
                    "stories": {},
                    "comparison": {},
                    "rescan": {},
                }
                for tool, args in calls.items():
                    answer = await client.call_tool(tool, args, raise_on_error=False)
                    assert answer.is_error and state in answer.content[0].text
                    assert answer.structured_content is None
                assert explorer_mcp_session._contract_revision_call(root)["revision"] == revision

            try:
                await blocked("pending")
                assert not closed.is_set()
            finally:
                release.set()
            async with asyncio.timeout(30):
                while (result := await info())["scan_state"] == "pending":
                    await asyncio.sleep(0.05)
            if fail:
                assert "test publication failure" in result["message"]
                await blocked("failed")
                assert closed.is_set()
                return
            assert result["scan_state"] == "ready"
            assert result["capabilities"]["code_analysis"] is True
            assert result["capabilities"]["verification_queries"] is True
            assert not closed.is_set()
            read = (await client.call_tool("contract_read", {})).structured_content
            assert read["revision"] == revision
            found = (await client.call_tool("code_search", {"text": "value"})).structured_content
            assert found["items"]
            assert (await client.call_tool("overview", {})).structured_content["items"]
            (root / "src/app/b/__init__.py").write_text("def changed(): pass\n")
            rescan = (await client.call_tool("rescan", {})).structured_content
            assert rescan["outcome"] == "completed"
            assert rescan["previous_snapshot"] == result["snapshot_id"]
            assert rescan["snapshot"] != result["snapshot_id"]
            refreshed = await info()
            assert refreshed["scan_state"] == "ready"
            assert refreshed["snapshot_id"] == rescan["snapshot"]
            assert (await client.call_tool("search", {"text": "changed"})).structured_content[
                "items"
            ]

    def run(server, **kwargs):
        asyncio.run(drive(server))

    monkeypatch.setattr(publisher, "_prepare_snapshot", slow)
    if fail:
        monkeypatch.setattr(explorer_mcp_session, "query", reject_snapshot)
    monkeypatch.setattr(fastmcp.FastMCP, "run", run)
    main(["mcp", "--root", str(root)])
    assert closed.is_set()


def test_cancel_transport_during_initial_scan(tmp_path: Path, monkeypatch: pytest.MonkeyPatch):
    started, cancelled, closed = Event(), Event(), Event()

    def scan(*args, lease, **kwargs):
        lease.callback(closed.set)
        started.set()
        assert cancelled.wait(5)
        raise OSError("scan failed after disconnect")

    def disconnect():
        assert started.wait(5) and not closed.is_set()
        try:
            raise asyncio.CancelledError
        finally:
            cancelled.set()

    monkeypatch.setattr(core_binary, "locate_core", lambda: Path(sys.executable))
    monkeypatch.setattr(publisher, "_prepare_snapshot", scan)
    record_server(monkeypatch, during_run=disconnect)
    with pytest.raises(asyncio.CancelledError):
        main(["mcp", "--root", str(tmp_path)])
    assert closed.is_set()


def test_pinned_snapshot_is_immediately_readable(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, release_core: Path
):
    root = tmp_path / "repo"
    make_repo(root)
    path, _, _ = publish_rust_store(
        root,
        release_core,
        {
            "protocol": "archkeel-core-scan-2",
            "mode": "verification",
            "root": str(root),
            "config": "archkeel.toml",
            "explorer": True,
        },
        cache=tmp_path / "cache",
    )

    def read():
        assert tools["overview"]()["snapshot"] == path.stem
        assert tools["rescan"]()["cause"] == "pinned_snapshot"
        assert tools["limitations"]()["frame"] is True
        # A cursor of another snapshot is refused (the snapshot of the first page is expected).
        with pytest.raises(ValueError):
            tools["limitations"](cursor="1", snapshot="another")

    tools = record_server(monkeypatch, during_run=read)
    main(["mcp", "--root", str(root), "--snapshot", str(path)])
    with sqlite3.connect(path) as db:
        db.execute("DELETE FROM snapshot_meta")
    with pytest.raises(ValueError, match="incomplete Explorer snapshot"):
        main(["mcp", "--root", str(root), "--snapshot", str(path)])


def test_target_refusal_reports_the_exact_core_issues_on_stderr(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root, refusal = refused_target(tmp_path, release_core, monkeypatch)
    result = subprocess.run(
        [sys.executable, "-m", "archkeel.cli", "mcp", "--root", str(root), "--target"],
        capture_output=True,
        text=True,
        check=False,
        timeout=30,
    )
    assert result.returncode == 2
    assert not result.stdout
    assert json.loads(result.stderr)["issues"] == list(refusal.issues)


def _start_without(module: str) -> subprocess.CompletedProcess[str]:
    """Start `archkeel mcp` in a new process: this one has the transport loaded already."""
    script = (
        f"import sys; sys.modules[{module!r}] = None; from archkeel.cli import main; "
        "raise SystemExit(main(['mcp', '--code', '--root', '.']))"
    )
    return subprocess.run([sys.executable, "-c", script], capture_output=True, text=True)


@pytest.mark.parametrize("module", ["fastmcp", "starlette"], ids=["direct", "nested"])
def test_a_broken_installation_names_the_missing_package_and_the_install_command(
    module: str,
) -> None:
    done = _start_without(module)
    assert done.returncode == 2 and not done.stdout
    assert "installation is not complete" in done.stderr and module in done.stderr
    assert pip_install_command(shlex.quote(sys.executable)) in done.stderr
    assert "Traceback" not in done.stderr


@pytest.mark.parametrize(
    ("kernel", "expected"),
    [
        ("root:xnu-13432.41.4~25/RELEASE_X86_64", "not available on an Intel Mac"),
        ("root:xnu-13432.41.4~25/RELEASE_ARM64_T6050", "Install a Python for arm64"),
    ],
    ids=["intel-mac", "intel-python-on-apple-silicon"],
)
def test_a_python_for_intel_on_macos_gets_its_own_reason(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str], kernel: str, expected: str
) -> None:
    monkeypatch.setitem(sys.modules, "fastmcp", None)
    monkeypatch.setattr(sys, "platform", "darwin")
    monkeypatch.setattr("platform.machine", lambda: "x86_64")
    monkeypatch.setattr("platform.version", lambda: kernel)
    assert main(["mcp", "--code", "--root", "."]) == 2
    output = capsys.readouterr()
    assert expected in output.err and "Studio" in output.err and "pip install" not in output.err
    assert not output.out


@pytest.mark.parametrize("system", ["darwin", "linux", "win32"])
@pytest.mark.parametrize("machine", ["x86_64", "arm64"])
def test_the_dependency_marker_and_the_message_use_one_condition(
    monkeypatch: pytest.MonkeyPatch, system: str, machine: str
) -> None:
    project = tomllib.loads((Path(__file__).parents[1] / "pyproject.toml").read_text())["project"]
    [transport] = [
        found for found in map(Requirement, project["dependencies"]) if found.name == "fastmcp-slim"
    ]
    assert transport.marker is not None
    installed = transport.marker.evaluate({"sys_platform": system, "platform_machine": machine})
    monkeypatch.setattr(sys, "platform", system)
    monkeypatch.setattr("platform.machine", lambda: machine)
    assert ("installation is not complete" in missing_transport(ImportError("x"))) == installed


def test_an_import_error_of_archkeel_itself_keeps_its_name() -> None:
    done = _start_without("archkeel.explorer.mcp.limitations")
    assert done.returncode == 1 and "installation is not complete" not in done.stderr
    assert "ImportError" in done.stderr or "ModuleNotFoundError" in done.stderr
    assert "archkeel.explorer.mcp.limitations" in done.stderr
