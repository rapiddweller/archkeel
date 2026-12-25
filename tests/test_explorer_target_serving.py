# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""MCP and CLI Target serving, marker-6 documents, and Studio mode selection."""

import json
import sys
from pathlib import Path

import pytest
from mcp_recording import record_server
from test_cli_optional_toml_explore import _commit, _run_explore_once

from archkeel.cli import core_explorer, core_only
from archkeel.exchange import core_binary
from archkeel.exchange.native_scan import SCAN_PROTOCOL
from archkeel.explorer.mcp import server as explorer_mcp
from archkeel.explorer.publish import current_store, prepare
from archkeel.explorer.query.dispatch import query


def test_mcp_starts_from_target_without_snapshot(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    release_core: Path,
) -> None:
    root = tmp_path / "empty"
    root.mkdir()
    (root / ".archkeel.json").write_text(
        json.dumps({"schema": "archkeel-contract-6", "id": "empty", "responsibilities": ["Empty"]}),
        encoding="utf-8",
    )
    requests = []
    real_exchange = current_store.exchange

    def spy_exchange(binary, command, payload, **kwargs):
        requests.append((command, json.loads(payload)))
        return real_exchange(binary, command, payload, **kwargs)

    def during_run() -> None:
        assert registered["overview"]()["artifact"]["kind"] == "target"
        assert registered["verdict"]()["reason"] == "no verification"

    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    seen = {}
    registered = record_server(monkeypatch, seen=seen, during_run=during_run)
    monkeypatch.setattr(sys, "argv", ["archkeel-mcp", "--target", "--root", str(root)])
    monkeypatch.setattr(prepare, "locate_core", lambda: release_core)
    monkeypatch.setattr(current_store, "exchange", spy_exchange)
    explorer_mcp.main()
    assert seen["version"] == core_binary.installed_version()
    assert [request["mode"] for _, request in requests] == ["contract_v2"]


@pytest.mark.parametrize("command", ["studio", "explore"])
def test_target_command_serves_without_git_or_scan(
    tmp_path: Path, monkeypatch, capsys, command, release_core: Path
):
    root = tmp_path / "empty"
    root.mkdir()
    (root / ".archkeel.json").write_text(
        json.dumps({"schema": "archkeel-contract-6", "id": "empty", "responsibilities": ["Empty"]}),
        encoding="utf-8",
    )
    requests = []
    real_exchange = current_store.exchange

    def spy_exchange(binary, kind, payload, **kwargs):
        requests.append((kind, json.loads(payload)))
        return real_exchange(binary, kind, payload, **kwargs)

    class Server:
        server_port = 1234

        def __init__(
            self, path, served_root, port, confirm, fingerprint, core, assets_dir, reasons, token
        ):
            assert served_root == root
            assert fingerprint is None and core() == release_core
            self.snapshot = path  # the launch reads it to record the first run
            assert query(path, root, "overview", {})["artifact"]["kind"] == "target"

        def __enter__(self):
            return self

        def __exit__(self, *args):
            return None

        def set_rescan(self, rescan, runs, collect=None):
            assert len(runs) == 1
            self.rescan = rescan
            self.runs = runs

        def serve_forever(self):
            pass

    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    monkeypatch.setattr(current_store, "exchange", spy_exchange)
    monkeypatch.setattr(core_explorer, "open_server", Server)
    assert core_only.run([command, "--target", "--root", str(root), "--json", "--no-open"]) == 0
    result = json.loads(capsys.readouterr().out)
    assert result["command"] == command
    assert result["root"] == str(root)
    assert [request["mode"] for _, request in requests] == ["contract_v2"]


def test_target_keeps_the_marker_6_documents_and_holds_through_shared_query(
    tmp_path: Path, core_binary: Path
) -> None:
    """The v6 documents travel whole, from the Core result to the queries."""
    api = {
        "schema": "archkeel-contract-6",
        "id": "api",
        "responsibilities": ["Serve one call."],
        "provides": [
            {
                "id": "calls",
                "operations": [
                    {
                        "name": "fetch",
                        "binding": "pkg.api:fetch",
                        "async": True,
                        "signature": {
                            "parameters": [{"name": "cursor", "type": {"optional": "text"}}],
                            "returns": "bool",
                        },
                        "errors": ["Failure"],
                    }
                ],
            }
        ],
        "types": [
            {"kind": "record", "name": "Failure", "fields": [{"name": "message", "type": "text"}]}
        ],
    }
    root = {
        "schema": "archkeel-contract-6",
        "id": "app",
        "responsibilities": ["Use the api."],
        "requires": [
            {
                "component": "api",
                "rationale": "Fetch.",
                "through": ["calls.fetch"],
                "obligation": "required",
            }
        ],
    }
    (tmp_path / ".archkeel.json").write_text(json.dumps(root), encoding="utf-8")
    (tmp_path / "api").mkdir()
    (tmp_path / "api" / ".archkeel.json").write_text(json.dumps(api), encoding="utf-8")
    path, _, _ = current_store.publish_rust_store(
        tmp_path.resolve(),
        core_binary,
        {
            "protocol": SCAN_PROTOCOL,
            "mode": "contract_v2",
            "root": str(tmp_path.resolve()),
            "config": "archkeel.toml",
        },
        cache=tmp_path.parent / f"target-cache-{tmp_path.name}",
    )
    with current_store.open_snapshot(path) as db:
        docs = {
            r[0]: json.loads(r[1])
            for r in db.execute("SELECT path, body_json FROM declared_document")
        }
    assert docs == {".archkeel.json": root, "api/.archkeel.json": api}
    scene = query(path, tmp_path, "map", {})
    overview = query(path, tmp_path, "overview", {"parent": "component:api"})
    assert overview["contract_document"] == api
    assert not {"contract_node", "contract_marker"} & overview.keys()
    assert overview["contract_path"] == "api/.archkeel.json"
    assert "declared_uml" not in scene, "the schema never allows declared_uml: null"
    held = {(hold["capability"], hold["item"]) for hold in scene["declared_hold"]}
    assert ("X9 obligation", "requires api") in held
    assert ("S8 signature conformity", "provides.calls.fetch") in held


def test_studio_dot_verifies_a_contract_and_only_serves_target_on_request(
    tmp_path: Path, release_core: Path, monkeypatch, capsys
) -> None:
    root = tmp_path / "demo"
    root.mkdir()
    monkeypatch.chdir(root)
    valid = {
        "schema": "archkeel-contract-6",
        "id": "demo",
        "responsibilities": ["Serve the demo."],
    }
    (root / ".archkeel.json").write_text(json.dumps(valid), encoding="utf-8")
    for args, kind, message in (
        # A contract requests Verification, which refuses as `validate` does (AD-3997).
        (["studio", "."], "collection_refused", "is in no Git repository"),
        (["studio", ".", "--discovery"], "core_error", "Git work tree with a commit"),
    ):
        code, doc, _, observed = _run_explore_once(
            args, release_core, tmp_path, monkeypatch, capsys
        )
        assert code == 2 and not observed, doc
        assert doc["refusal"]["kind"] == kind, doc
        assert message in doc["refusal"]["message"], doc

    code, doc, _, observed = _run_explore_once(
        ["studio", ".", "--target"], release_core, tmp_path, monkeypatch, capsys
    )
    assert code == 0, doc
    assert observed["root"] == root.resolve()
    assert observed["overview"]["artifact"]["kind"] == "target"

    (root / "tsconfig.json").write_text('{"include":["src"]}', encoding="utf-8")
    (root / "src").mkdir()
    (root / "src/app.ts").write_text("export const value = 1;", encoding="utf-8")
    _commit(root)
    code, doc, _, observed = _run_explore_once(
        ["studio", "."], release_core, tmp_path, monkeypatch, capsys
    )
    assert code == 0, doc
    assert observed["overview"]["artifact"]["kind"] == "verification"


def test_studio_target_refuses_an_invalid_contract_tree(
    tmp_path: Path, release_core: Path, monkeypatch, capsys
) -> None:
    root = tmp_path / "project"
    root.mkdir()
    monkeypatch.chdir(root)
    (root / ".archkeel.json").write_text('{"schema":"archkeel-contract-6"}', encoding="utf-8")
    code, doc, _, observed = _run_explore_once(
        ["studio", ".", "--target"], release_core, tmp_path, monkeypatch, capsys
    )
    assert code == 2 and not observed, doc
    assert doc.get("issues"), doc
    issue = doc["issues"][0]
    assert issue["kind"] == "invalid_node"
    assert issue["path"] == ".archkeel.json"
    assert core_only.run(["studio", ".", "--target", "--no-open", "--port", "0", "--text"]) == 2
    text = capsys.readouterr().out
    assert f"invalid_node: .archkeel.json: {issue['message']}" in text
    assert "fix the contract issues above" in text
    assert not list((tmp_path / "cache").rglob("*.sqlite3"))
