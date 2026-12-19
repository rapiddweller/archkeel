# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Explorer enables native compiler facts only for an approved explicit Verification."""

import os
from contextlib import ExitStack
from http.client import HTTPConnection
from pathlib import Path
from threading import Thread

import pytest
from test_explorer_identity_freshness import _init_repo

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_json import CoreError
from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.mcp.session import _ActiveSession, _live_session, _Mode, rescan_tools
from archkeel.explorer.publish import current_store as publisher
from archkeel.explorer.publish.prepare import prepare_snapshot


def test_compiler_policy_reaches_both_children_and_freshness_probe(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    root, binary = _init_repo(tmp_path)
    project = ProjectRoot.of(root, None)
    calls: list[tuple[str, str]] = []
    exchange = publisher.exchange

    def observe(
        binary: str,
        kind: str,
        request: bytes,
        *,
        suppress_build: bool,
        arguments: tuple[str, ...] = (),
        max_output_bytes: int | None = None,
    ) -> tuple[bytes, int]:
        calls.append((kind, "0" if suppress_build else os.environ["ARCHKEEL_ALLOW_BUILD"]))
        assert os.environ["ARCHKEEL_ALLOW_BUILD"] == "1"
        return exchange(
            binary,
            kind,
            request,
            suppress_build=suppress_build,
            arguments=arguments,
            max_output_bytes=max_output_bytes,
        )

    monkeypatch.setattr(publisher, "exchange", observe)

    ordinary, ordinary_id = prepare_snapshot(project, binary, observed=False)
    assert calls == [("check-identity", "0"), ("scan", "0")]
    calls.clear()

    explicit, explicit_id = prepare_snapshot(
        project, binary, observed=False, collect_compiler_facts=True
    )
    assert calls == [("check-identity", "1"), ("scan", "1")]
    assert ordinary != explicit
    assert ordinary_id.source == explicit_id.source
    assert ordinary_id.contract != explicit_id.contract

    calls.clear()
    fresh = publisher.check_store_identity(explicit, root, binary, cached=True)
    assert fresh is not None
    assert fresh.identity() == explicit_id
    assert fresh.state is publisher.StoreState.FRESH
    assert calls == [("check-identity", "0"), ("check-identity", "1")]

    calls.clear()
    fresh_ordinary = publisher.check_store_identity(ordinary, root, binary, cached=True)
    assert fresh_ordinary is not None
    assert fresh_ordinary.identity() == ordinary_id
    assert fresh_ordinary.state is publisher.StoreState.FRESH
    assert calls == []

    (root / "src/a.py").write_text("value = 3\n")
    stale_explicit = publisher.check_store_identity(explicit, root, binary)
    assert stale_explicit is not None
    assert stale_explicit.state is not publisher.StoreState.FRESH
    assert stale_explicit.evidence_key != explicit_id.source
    assert calls == [("check-identity", "0")]


@pytest.mark.parametrize("env_value", [None, "0"])
def test_explicit_collection_cannot_override_the_operator_denial(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, env_value: str | None
) -> None:
    if env_value is None:
        monkeypatch.delenv("ARCHKEEL_ALLOW_BUILD", raising=False)
    else:
        monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", env_value)
    with pytest.raises(CoreError, match="require operator approval"):
        publisher.current_store(
            ProjectRoot.of(tmp_path, None), discovery=False, collect_compiler_facts=True
        )


@pytest.mark.parametrize(("discovery", "code_layer"), [(True, False), (False, True)])
def test_discovery_and_code_cannot_request_compiler_collection(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, discovery: bool, code_layer: bool
) -> None:
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    with pytest.raises(CoreError, match="require a Verification Base scan"):
        publisher.current_store(
            ProjectRoot.of(tmp_path, None),
            discovery=discovery,
            code_layer=code_layer,
            collect_compiler_facts=True,
        )


def test_only_the_named_mcp_tool_requests_compilation(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    root, _ = _init_repo(tmp_path)
    with ExitStack() as lease:
        session, root, probe = _live_session(root, None, False, lease)
        ordinary = session.current().path
        tools = {tool.__name__: tool for tool in rescan_tools(session, root, probe)}
        tools["collect_compiler_facts"]()
        assert session.current().path != ordinary
        tools["rescan"]()
        assert session.current().path == ordinary
        for mode in (_Mode.DISCOVERY, _Mode.TARGET, _Mode.PINNED_SNAPSHOT):
            other = _ActiveSession(ordinary, mode=mode)
            assert all(
                tool.__name__ != "collect_compiler_facts"
                for tool in rescan_tools(other, root, None)
            )


@pytest.mark.usefixtures("studio_assets")
def test_only_the_local_compiler_post_uses_the_compiler_publisher(tmp_path: Path) -> None:
    plain = tmp_path / "ordinary.sqlite3"
    enabled = tmp_path / "explicit.sqlite3"
    with _ExplorerServer(plain, tmp_path, 0) as server:
        host = f"127.0.0.1:{server.server_port}"

        def post(action: str, origin: str) -> int:
            conn = HTTPConnection(host, timeout=5)
            try:
                conn.request(
                    "POST", f"/api/v1/contract/{action}", body=b"", headers={"Origin": origin}
                )
                return conn.getresponse().status
            finally:
                conn.close()

        thread = Thread(target=server.serve_forever)
        thread.start()
        try:
            local = "http://" + host
            assert post("collect-compiler-facts", local) == 409
            server.set_rescan(lambda: (plain, []), [], lambda: (enabled, []))
            assert post("collect-compiler-facts", "https://example.org") == 403
            assert server.snapshot == plain
            assert post("collect-compiler-facts", local) == 200
            assert server.snapshot == enabled
            assert post("rescan", local) == 200
            assert server.snapshot == plain
        finally:
            server.shutdown()
            thread.join(timeout=5)
