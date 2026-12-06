# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Exercise Target publication against the built Core and real transports."""

import asyncio
import json
import os
import shutil
import subprocess
import sys
from contextlib import ExitStack
from dataclasses import replace
from pathlib import Path
from queue import Queue
from threading import Thread
from urllib.parse import urlencode
from urllib.request import urlopen

import pytest

from archkeel.cli import core_explorer, core_target
from archkeel.explorer_queries import query
from archkeel.explorer_store import SnapshotIdentity, open_snapshot

ROOT = Path(__file__).resolve().parents[1]
FIXTURES = ROOT / "fixtures"


def _copy(tmp_path: Path, name: str) -> Path:
    return Path(shutil.copytree(FIXTURES / name, tmp_path / name))


def _response(url: str, operation: str, **args: str) -> dict:
    with urlopen(f"{url}api/v1/{operation}?{urlencode(args)}", timeout=10) as response:
        return json.load(response)


@pytest.mark.parametrize("command", ["studio", "explore"])
@pytest.mark.parametrize("name", ["target-shop", "target-empty"])
@pytest.mark.usefixtures("studio_assets")
def test_real_target_http(tmp_path: Path, release_core: Path, command: str, name: str) -> None:
    root = _copy(tmp_path, name)
    env = os.environ | {"XDG_CACHE_HOME": str(tmp_path / "cache")}
    process = subprocess.Popen(
        [
            sys.executable,
            "-m",
            "archkeel.cli",
            command,
            "--target",
            "--root",
            str(root),
            "--no-open",
            "--json",
        ],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        env=env,
    )
    try:
        assert process.stdout is not None
        lines: Queue[str] = Queue()
        Thread(target=lambda: lines.put(process.stdout.readline()), daemon=True).start()
        result = json.loads(lines.get(timeout=30))
        assert result["outcome"] == "completed", result
        url = result["url"]
        overview = _response(url, "overview")
        contract = core_target.read_contract(root, release_core)
        assert overview["artifact"] == {
            "kind": "target",
            "contract_revision": contract.revision.digest,
        }
        parent = overview["items"][0]
        assert parent["id"] == ("component:app" if name == "target-shop" else "component:system")
        children = _response(url, "children", parent=parent["id"])["items"]
        assert len(children) == (4 if name == "target-shop" else 2)
        scene = _response(url, "map", parent=parent["id"])
        assert scene["items"]
        if name == "target-shop":
            assert overview["layers"][0]["layers"] == ["Edge", "Adapters", "Core"]
            assert overview["declared_rules"][0]["id"] == "shop-layers"
            assert parent["decided_by"] == "architect"
            assert {group["name"] for group in scene["groups"]} == {"Edge", "Adapters", "Core"}
            assert {group["name"]: group["layer_rank"] for group in scene["groups"]} == {
                "Edge": 0,
                "Adapters": 1,
                "Core": 2,
            }
            assert {item["name"]: item["layer"] for item in scene["items"]}["render"] == "Edge"
            assert {item["name"]: item["layer_rank"] for item in scene["items"]} == {
                "cli": 0,
                "render": 0,
                "store": 1,
                "model": 2,
            }
            edge_group = next(group["id"] for group in scene["groups"] if group["name"] == "Edge")
            assert all(
                item["parent"] == edge_group
                for item in scene["items"]
                if item["name"] in {"cli", "render"}
            )
            assert any(
                edge["kind"] == "requires" and edge["origin"] == "declared"
                for edge in scene["edges"]
            )
            relations = _response(url, "relations", element=parent["id"])["items"]
            assert any(row["decided_by"] == "architect" for row in relations)
        else:
            assert all(child["is_planned"] and child["planned"] for child in children)
            assert scene["groups"] == []
        for operation in ("verdict", "verify", "findings", "unknowns", "windows", "rules"):
            answer = _response(url, operation)
            assert (answer["status"], answer["reason"]) == ("not_available", "no verification")
    finally:
        if process.poll() is None:
            process.terminate()
        process.communicate(timeout=10)


@pytest.mark.parametrize(
    ("kind", "expected"),
    [
        ("duplicate", "duplicate_id"),
        ("unknown", "unknown_reference"),
        ("old", "invalid_node"),
        ("malformed", "invalid_node"),
        ("missing", "missing_root"),
    ],
)
def test_real_refusals_do_not_publish(
    tmp_path: Path, release_core: Path, kind: str, expected: str
) -> None:
    root = _copy(tmp_path, "target-shop")
    main = root / ".archkeel.json"
    if kind == "duplicate":
        main.write_text((root / "cli/.archkeel.json").read_text())
    elif kind == "unknown":
        document = json.loads(main.read_text())
        document["requires"][0]["component"] = "missing"
        main.write_text(json.dumps(document))
    elif kind == "old":
        main.write_text('{"schema_version":"3.26.0","components":[],"rules":[]}')
    elif kind == "malformed":
        main.write_text("{")
    else:
        main.rename(root / "old.json")
    cache = tmp_path / "cache"
    completed = subprocess.run(
        [sys.executable, "-m", "archkeel.cli", "studio", "--target", "--root", str(root), "--json"],
        capture_output=True,
        text=True,
        env=os.environ | {"XDG_CACHE_HOME": str(cache)},
        timeout=30,
        check=False,
    )
    result = json.loads(completed.stdout)
    assert completed.returncode != 0
    assert result["issues"][0]["kind"] == expected
    assert result["status"] is None
    assert not list(cache.rglob("*.sqlite3"))


def test_real_revision_and_request_log(tmp_path: Path, release_core: Path, monkeypatch) -> None:
    root = _copy(tmp_path, "target-shop")
    requests = []
    exchange = core_target.exchange

    def logged(binary, command, payload, **kwargs):
        requests.append((command, json.loads(payload)))
        return exchange(binary, command, payload, **kwargs)

    monkeypatch.setattr(core_target, "exchange", logged)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    with ExitStack() as lease:
        first = core_target.read_contract(root, release_core)
        first_path, _ = core_explorer.prepare_target(root, lease, release_core)
        assert query(first_path, root, "overview", {})["artifact"]["contract_revision"] == (
            first.revision.digest
        )
        with open_snapshot(first_path) as db:
            files = json.loads(db.execute("SELECT files FROM contract_revision").fetchone()[0])
        assert files == first.revision.files
        file = root / "model/.archkeel.json"
        node = json.loads(file.read_text())
        node["responsibilities"].append("Name the order.")
        file.write_text(json.dumps(node))
        second = core_target.read_contract(root, release_core)
        second_path, _ = core_explorer.prepare_target(root, lease, release_core)
        assert query(second_path, root, "overview", {})["artifact"]["contract_revision"] == (
            second.revision.digest
        )
        assert first.revision.digest != second.revision.digest
    assert [request["mode"] for _, request in requests] == ["contract_v2"] * 4


@pytest.mark.parametrize("invalid", ["entities", "member_provenance"])
def test_real_core_refuses_invalid_uml(tmp_path: Path, release_core: Path, invalid: str) -> None:
    root = _copy(tmp_path, "target-uml")
    path = root / ".archkeel.json"
    node = json.loads(path.read_text())
    uml = node["declarations"]["uml"]
    if invalid == "entities":
        uml["entities"] = None
    else:
        member = next(item for item in uml["entities"] if item["id"] == "accept")
        member.pop("provenance")
    path.write_text(json.dumps(node))
    with pytest.raises(core_target.TargetRefused):
        core_target.read_contract(root, release_core)


def test_real_duplicate_requires_keep_each_declaration(tmp_path: Path, release_core: Path) -> None:
    root = _copy(tmp_path, "target-shop")
    file = root / "store/.archkeel.json"
    node = json.loads(file.read_text())
    node["requires"].append(
        {
            "component": "model",
            "rationale": "Read the order type.",
            "through": ["shop.model:Order"],
            "decided_by": "architect",
        }
    )
    node["requires"].append(dict(node["requires"][0]))
    file.write_text(json.dumps(node))
    contract = core_target.read_contract(root, release_core)
    paths = [tmp_path / "first.sqlite", tmp_path / "second.sqlite"]
    for path, item in zip(
        paths, (contract, replace(contract, requires=contract.requires[::-1])), strict=True
    ):
        core_target.publish_target(path, root, SnapshotIdentity("rev", "policy", "tree"), item)
    results = [
        query(path, root, "relations", {"element": "component:store"})["items"] for path in paths
    ]
    rows = [[row for row in result if row["target"] == "component:model"] for result in results]
    assert len(rows[0]) == 3
    assert {row["id"] for row in rows[0]} == {row["id"] for row in rows[1]}
    assert len({row["id"] for row in rows[0]}) == 3
    assert {(row["rationale"], tuple(row["through"]), row["decided_by"]) for row in rows[0]} == {
        ("Store the order model.", (), None),
        ("Read the order type.", ("shop.model:Order",), "architect"),
    }
    for row in rows[0]:
        evidence = query(paths[0], root, "evidence", {"relation": row["id"]})
        assert evidence["relation"]["id"] == row["id"]
    scene = query(paths[0], root, "map", {"parent": "component:app"})
    edge = next(edge for edge in scene["edges"] if edge["source"] == "component:store")
    assert edge["aggregate"] and edge["count"] == 3
    details = query(paths[0], root, "relations", {"aggregate": edge["aggregate_id"]})
    assert {row["id"] for row in details["items"]} == {row["id"] for row in rows[0]}


@pytest.mark.parametrize("with_nodes", [True, False])
def test_owner_target_publishes_the_scoped_node(
    tmp_path: Path, release_core: Path, with_nodes: bool
) -> None:
    root = _copy(tmp_path, "archkeel-target")
    contract = core_target.read_contract(root, release_core)
    if not with_nodes:
        contract = replace(contract, nodes=None)
    snapshot = tmp_path / "target.sqlite"
    core_target.publish_target(snapshot, root, SnapshotIdentity("rev", "policy", "tree"), contract)

    parent = {"parent": "component:model"}
    overview = query(snapshot, root, "overview", parent)
    assert overview["artifact"]["contract_revision"] == contract.revision.digest
    pair = {"contract_path", "contract_node"}
    assert pair.isdisjoint(query(snapshot, root, "overview", {}))
    assert pair.isdisjoint(query(snapshot, root, "overview", {"parent": "component:missing"}))

    scene = query(snapshot, root, "map", parent)
    model = scene["scope_chain"][-1]
    search = query(snapshot, root, "search", {"text": "model"})
    assert "contract_node" not in model
    if with_nodes:
        path = "core/model/.archkeel.json"
        assert model["contract_path"] == overview["contract_path"] == path
        found = next(row for row in search["items"] if row["id"] == model["id"])
        assert found["contract_path"] == path
        assert overview["contract_node"] == json.loads((root / path).read_text())
        assert "through" not in overview["contract_node"]["requires"][0]
        leaf = query(snapshot, root, "overview", {"parent": "component:inventory"})
        assert leaf["items"] == []
        assert leaf["contract_node"]["id"] == "inventory"
    else:
        assert pair.isdisjoint(overview)
        assert pair.isdisjoint(model)
        assert all(pair.isdisjoint(item) for item in search["items"])


def test_real_mcp_target_without_snapshot(tmp_path: Path, release_core: Path, monkeypatch) -> None:
    pytest.importorskip("fastmcp")
    from fastmcp import Client
    from fastmcp.client.transports import StdioTransport

    root = _copy(tmp_path, "target-shop")
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))

    async def drive() -> None:
        transport = StdioTransport(
            sys.executable, ["-m", "archkeel.explorer_mcp", "--target", "--root", str(root)]
        )
        async with Client(transport) as client:
            overview = (await client.call_tool("overview", {})).structured_content
            assert overview["artifact"]["kind"] == "target"
            for name, args in (
                ("children", {"parent": "component:app"}),
                ("map", {"parent": "component:app"}),
                ("relations", {"element": "component:app"}),
            ):
                result = await client.call_tool(name, args)
                assert not result.is_error
                assert result.structured_content["items"]

    asyncio.run(drive())
