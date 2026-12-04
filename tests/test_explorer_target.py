# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A declared architecture has no verification result."""

import json
import sqlite3
import sys
from pathlib import Path
from types import SimpleNamespace

import pytest
from jsonschema import validate

from archkeel import explorer_mcp
from archkeel.cli import core_explorer, core_only, core_target
from archkeel.explorer_queries import ContractRevision, populate, query
from archkeel.explorer_store import SnapshotIdentity, open_snapshot, publish_snapshot
from archkeel.explorer_stories import list_stories


def test_target_queries_keep_declarations_without_verification(tmp_path: Path) -> None:
    path = tmp_path / "target.sqlite"
    revision = ContractRevision("digest", {".archkeel.json": "file-digest"})
    topology = {
        "version": 1,
        "components": [{"id": "shop", "name": "Shop", "parent": None, "planned": True}],
        "modules": [],
        "edges": [],
    }

    def build(db: sqlite3.Connection) -> None:
        populate(db, topology, tmp_path, contract_revision=revision)

    publish_snapshot(
        path, SnapshotIdentity("rev", "cache-policy", "source"), build, "not collected"
    )
    overview = query(path, tmp_path, "overview", {})
    assert overview["artifact"] == {"kind": "target", "contract_revision": "digest"}
    assert overview["items"][0]["planned"] is True
    assert overview["coverage"] is None
    with pytest.raises(ValueError, match="without collected evidence"):
        list_stories(tmp_path, path)
    with open_snapshot(path) as db:
        tables = {row[0] for row in db.execute("SELECT name FROM sqlite_schema WHERE type='table'")}
        assert not tables.intersection({"verdict", "violation", "gap", "frame"})
        assert db.execute("SELECT digest,files FROM contract_revision").fetchone()[0] == "digest"
    for operation in ("verdict", "verify", "findings", "unknowns", "windows", "rules"):
        assert query(path, tmp_path, operation, {}) == {
            "snapshot": path.stem,
            "status": "not_available",
            "reason": "no verification",
        }


def test_contract_exchange_and_projection_do_not_scan(tmp_path: Path, monkeypatch) -> None:
    request_log = []
    result = {
        "outcome": "completed",
        "revision": {"digest": "a" * 64, "files": {".archkeel.json": "b" * 64}},
        "git_head": None,
        "dirty": None,
        "issues": [],
        "components": [
            {
                "id": "shop",
                "path": ".",
                "parent": None,
                "name": "Shop",
                "responsibilities": ["Sell goods"],
                "forbidden_responsibilities": [],
                "layer": None,
                "planned": True,
                "public": [],
                "scan": None,
            },
            {
                "id": "cart",
                "path": "cart",
                "parent": "shop",
                "name": "cart",
                "responsibilities": [],
                "forbidden_responsibilities": [],
                "layer": None,
                "planned": False,
                "public": ["cart"],
                "scan": None,
            },
        ],
        "requires": [{"source": "shop", "target": "cart", "rationale": "Use cart", "through": []}],
        "layers": [{"rule": "layers", "layers": ["api", "domain"]}],
    }
    schema = Path(__file__).parents[1] / "schema/archkeel-core-contract-1.schema.json"
    validate(result, json.loads(schema.read_text()))

    def exchange(binary, command, payload):
        request_log.append((command, json.loads(payload)))
        return json.dumps(result).encode(), 0

    monkeypatch.setattr(core_target, "exchange", exchange)
    monkeypatch.setattr(core_target, "confirm", lambda binary: None)
    contract = core_target.read_contract(tmp_path, Path("/core"))
    path = tmp_path / "target.sqlite"
    identity = SnapshotIdentity("rev", "cache-policy", "source")
    core_target.publish_target(path, tmp_path, identity, contract)
    assert [entry[1]["mode"] for entry in request_log] == ["contract"]
    assert all(entry[0] == "scan" for entry in request_log)
    overview = query(path, tmp_path, "overview", {})
    assert overview["artifact"]["contract_revision"] == "a" * 64
    assert overview["layers"] == [{"rule": "layers", "layers": ["api", "domain"]}]
    with open_snapshot(path) as db:
        assert json.loads(db.execute("SELECT files FROM contract_revision").fetchone()[0]) == {
            ".archkeel.json": "b" * 64
        }
    shop = overview["items"][0]
    assert shop["planned"] and shop["responsibilities"] == ["Sell goods"]
    assert query(path, tmp_path, "map", {})["items"][0]["planned"] is True
    relation = query(path, tmp_path, "relations", {"element": shop["id"]})["items"][0]
    assert relation["origin"] == "declared"


@pytest.mark.parametrize(
    "kind", ["duplicate_id", "unknown_reference", "invalid_node", "unsafe_path", "missing_root"]
)
def test_refused_contract_never_publishes(tmp_path: Path, monkeypatch, capsys, kind: str) -> None:
    root = tmp_path / "empty"
    root.mkdir()
    cache = tmp_path / "cache"
    binary = tmp_path / "core"
    binary.write_bytes(b"core")
    request_log = []
    issue = {"kind": kind, "path": ".archkeel.json", "component_id": None, "message": "bad"}
    response = {
        "outcome": "refused",
        "revision": None,
        "git_head": None,
        "dirty": None,
        "issues": [issue],
        "components": [],
        "requires": [],
        "layers": [],
    }

    def exchange(_binary, command, payload):
        request_log.append((command, json.loads(payload)))
        return json.dumps(response).encode(), 0

    monkeypatch.setenv("XDG_CACHE_HOME", str(cache))
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    monkeypatch.setattr(core_target, "confirm", lambda _: None)
    monkeypatch.setattr(core_target, "exchange", exchange)
    assert core_only.run(["studio", "--target", "--root", str(root), "--json"]) == 2
    result = json.loads(capsys.readouterr().out)
    assert result["issues"] == [issue]
    assert not list(cache.rglob("*.sqlite3"))
    assert [request["mode"] for _, request in request_log] == ["contract"]


def test_mcp_starts_from_target_without_snapshot(tmp_path: Path, monkeypatch) -> None:
    root = tmp_path / "empty"
    root.mkdir()
    binary = tmp_path / "core"
    binary.write_bytes(b"core")
    requests = []
    response = {
        "outcome": "completed",
        "revision": {"digest": "a" * 64, "files": {}},
        "git_head": None,
        "dirty": None,
        "issues": [],
        "components": [],
        "requires": [],
        "layers": [],
    }

    def exchange(_binary, command, payload):
        requests.append((command, json.loads(payload)))
        return json.dumps(response).encode(), 0

    class Server:
        def __init__(self, _name):
            self.tools = {}

        def tool(self, function):
            self.tools[function.__name__] = function

        def run(self, transport):
            assert transport == "stdio"
            assert self.tools["overview"]()["artifact"]["kind"] == "target"
            assert self.tools["verdict"]()["reason"] == "no verification"

    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setitem(sys.modules, "fastmcp", SimpleNamespace(FastMCP=Server))
    monkeypatch.setattr(sys, "argv", ["archkeel-mcp", "--target", "--root", str(root)])
    monkeypatch.setattr(core_explorer, "locate_core", lambda: binary)
    monkeypatch.setattr(core_target, "confirm", lambda _: None)
    monkeypatch.setattr(core_target, "exchange", exchange)
    explorer_mcp.main()
    assert [request["mode"] for _, request in requests] == ["contract"]


@pytest.mark.parametrize("command", ["studio", "explore"])
def test_target_command_serves_without_git_or_scan(tmp_path: Path, monkeypatch, capsys, command):
    root = tmp_path / "empty"
    root.mkdir()
    binary = tmp_path / "core"
    binary.write_bytes(b"core")
    requests = []
    response = {
        "outcome": "completed",
        "revision": {"digest": "a" * 64, "files": {}},
        "git_head": None,
        "dirty": None,
        "issues": [],
        "components": [],
        "requires": [],
        "layers": [],
    }

    def exchange(_binary, kind, payload):
        requests.append((kind, json.loads(payload)))
        return json.dumps(response).encode(), 0

    class Server:
        server_port = 1234

        def __init__(self, path, served_root, report, port, confirm, fingerprint):
            assert served_root == root
            assert report is None and fingerprint is None
            assert query(path, root, "overview", {})["artifact"]["kind"] == "target"

        def __enter__(self):
            return self

        def __exit__(self, *args):
            return None

        def serve_forever(self):
            pass

    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    monkeypatch.setattr(core_target, "confirm", lambda _: None)
    monkeypatch.setattr(core_target, "exchange", exchange)
    monkeypatch.setattr(core_explorer, "_ExplorerServer", Server)
    assert core_only.run([command, "--target", "--root", str(root), "--json", "--no-open"]) == 0
    result = json.loads(capsys.readouterr().out)
    assert result["root"] == str(root)
    assert [request["mode"] for _, request in requests] == ["contract"]
