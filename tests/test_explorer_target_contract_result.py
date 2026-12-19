# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The shell publishes Target stores from Core `contract_v2` and refuses malformed or invalid responses."""

import json
import sys
from contextlib import ExitStack
from pathlib import Path

import pytest

from archkeel.cli import core_only
from archkeel.exchange.core_json import CoreError
from archkeel.explorer.publish import current_store
from archkeel.explorer.publish.prepare import prepare_target
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.store import open_snapshot


def test_target_accepts_full_contract_from_core(
    tmp_path: Path, core_binary: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = Path(__file__).parents[1] / "fixtures/target-shop"
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    with ExitStack() as lease:
        snap, _ = prepare_target(root.resolve(), lease, core_binary)
    with open_snapshot(snap) as db:
        comp_count = db.execute("SELECT count(*) FROM element WHERE kind='component'").fetchone()[0]
        docs = {
            r[0]: json.loads(r[1])
            for r in db.execute("SELECT path, body_json FROM declared_document")
        }
    assert comp_count == 5
    assert docs[".archkeel.json"] == json.loads((root / ".archkeel.json").read_text())


def test_target_accepts_large_provenance_from_core(
    tmp_path: Path, core_binary: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    project_dir = tmp_path / "project"
    project_dir.mkdir()
    node = {
        "schema": "archkeel-contract-6",
        "id": "root",
        "responsibilities": [],
        "forbidden_responsibilities": [],
        "rules": [
            {
                "id": "cycles",
                "kind": "no_component_cycles",
                "rationale": "Avoid cycles.",
                "decided_by": "architect",
                "provenance": ["a" * ((1 << 20) + 1)],
            }
        ],
    }
    (project_dir / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    with ExitStack() as lease:
        snap, _ = prepare_target(project_dir.resolve(), lease, core_binary)
    overview = query(snap, project_dir, "overview", {})
    assert overview["declared_rules"][0]["id"] == "cycles"
    with open_snapshot(snap) as db:
        stored_doc = json.loads(
            db.execute(
                "SELECT body_json FROM declared_document WHERE path='.archkeel.json'"
            ).fetchone()[0]
        )
    assert stored_doc["rules"][0]["provenance"] == node["rules"][0]["provenance"]


def test_real_core_refuses_invalid_node(
    tmp_path: Path, core_binary: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    project_dir = tmp_path / "project"
    project_dir.mkdir()
    node = {
        "schema": "archkeel-contract-5",
        "id": "shop",
        "responsibilities": [],
        "forbidden_responsibilities": [],
        "rules": None,
    }
    (project_dir / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    with pytest.raises(current_store.TargetRefused) as refused, ExitStack() as lease:
        prepare_target(project_dir.resolve(), lease, core_binary)
    assert refused.value.issues[0]["kind"] == "invalid_node"


def test_store_receipt_rejects_repeated_json_keys(tmp_path: Path, monkeypatch) -> None:
    project_dir = tmp_path / "project"
    project_dir.mkdir()
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setattr(current_store, "confirm", lambda _: None)
    monkeypatch.setattr(
        current_store,
        "exchange",
        lambda *_, **__: (b'{"status":"refused","status":"built"}', 0),
    )
    with pytest.raises((CoreError, KeyError, ValueError)), ExitStack() as lease:
        prepare_target(project_dir, lease, Path("/core"))


@pytest.mark.skipif(sys.platform == "win32", reason="executable test script uses a POSIX shebang")
def test_oversized_core_result_is_refused_without_artifact(tmp_path, monkeypatch, capsys):
    root = tmp_path / "project"
    root.mkdir()
    cache = tmp_path / "cache"
    binary = tmp_path / "core"
    body = "sys.stdout.buffer.write(b'x'*((64<<20)+1))\n"
    binary.write_text(f"#!{sys.executable}\nimport sys\nsys.stdin.read()\n{body}")
    binary.chmod(0o755)
    monkeypatch.setenv("XDG_CACHE_HOME", str(cache))
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    assert core_only.run(["studio", "--target", "--root", str(root), "--json"]) == 2
    result = json.loads(capsys.readouterr().out)
    assert result["refusal"]["kind"] == "core_error", result["refusal"]
    assert "limit" in result["refusal"]["message"]
    assert not list(cache.rglob("*.sqlite3"))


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
    response = {"status": "refused", "issues": [issue]}

    def exchange(_binary, command, payload, **kwargs):
        request_log.append((command, json.loads(payload)))
        return json.dumps(response).encode(), 0

    monkeypatch.setenv("XDG_CACHE_HOME", str(cache))
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    monkeypatch.setattr(current_store, "confirm", lambda _: None)
    monkeypatch.setattr(current_store, "exchange", exchange)
    assert core_only.run(["studio", "--target", "--root", str(root), "--json"]) == 2
    result = json.loads(capsys.readouterr().out)
    assert result["issues"] == [issue]
    assert not list(cache.rglob("*.sqlite3"))
    assert [request["mode"] for _, request in request_log] == ["contract_v2"]
