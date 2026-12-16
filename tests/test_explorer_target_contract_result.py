# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The shell reads the contract result of the core and refuses a malformed one."""

import json
import sys
from dataclasses import fields
from pathlib import Path
from typing import get_type_hints

import pytest
from schema_oracle import CONTRACT, validator

from archkeel.cli import core_only
from archkeel.exchange.core_json import CoreError
from archkeel.explorer.publish import target as core_target
from archkeel.explorer.records.rows import ContractRevision

_REFUSALS = {
    "missing": "invalid contract result",
    "type": "dirty field is not a boolean",
    "nested_type": "revision.files is not an object",
}


@pytest.mark.parametrize("violation", ["missing", "extra", "type", "nested_extra", "nested_type"])
def test_contract_result_shape_violations(tmp_path: Path, monkeypatch, violation) -> None:
    """The shell refuses a missing or mistyped field. Only the schema refuses an extra field."""
    document = {
        "schema_version": "archkeel-core-contract-2",
        "outcome": "completed",
        "contract_schema": None,
        "contract": None,
        "revision": {"digest": "a" * 64, "files": {}},
        "git_head": None,
        "dirty": None,
        "issues": [],
        "components": [],
        "requires": [],
        "layers": [],
        "rules": [],
        "declarations": None,
    }
    assert validator(CONTRACT).is_valid(document)
    if violation == "missing":
        document.pop("requires")
    elif violation == "extra":
        document["unexpected"] = True
    elif violation == "type":
        document["dirty"] = "false"
    elif violation == "nested_extra":
        document["revision"]["extra"] = True
    else:
        document["revision"]["files"] = []
    assert not validator(CONTRACT).is_valid(document)
    monkeypatch.setattr(core_target, "confirm", lambda _: None)
    monkeypatch.setattr(
        core_target, "exchange", lambda *_, **__: (json.dumps(document).encode(), 0)
    )
    if violation in {"extra", "nested_extra"}:
        assert core_target.read_contract(tmp_path, Path("/core")).revision.digest == "a" * 64
    else:
        with pytest.raises(CoreError, match=_REFUSALS[violation]):
            core_target.read_contract(tmp_path, Path("/core"))


@pytest.mark.parametrize("version", ["archkeel-core-contract-1", None])
def test_a_wrong_or_missing_contract_version_is_refused_first(
    tmp_path: Path, monkeypatch, version
) -> None:
    document = {"outcome": "refused", "issues": []}
    if version is not None:
        document["schema_version"] = version
    monkeypatch.setattr(core_target, "confirm", lambda _: None)
    monkeypatch.setattr(
        core_target, "exchange", lambda *_, **__: (json.dumps(document).encode(), 0)
    )
    with pytest.raises(CoreError, match="schema version"):
        core_target.read_contract(tmp_path, Path("/core"))


def test_target_accepts_full_contract_from_core(core_binary: Path) -> None:
    root = Path(__file__).parents[1] / "fixtures/target-shop"
    result = core_target.read_contract(root.resolve(), core_binary)
    assert len(result.components) == 5
    assert result.contract_schema == "archkeel-contract-6"
    assert result.contract is not None
    assert len(result.contract["components"]) == 5
    assert result.documents is not None
    assert result.documents[".archkeel.json"] == json.loads((root / ".archkeel.json").read_text())


def test_target_accepts_large_provenance_from_core(tmp_path: Path, core_binary: Path) -> None:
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
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    result = core_target.read_contract(tmp_path.resolve(), core_binary)
    assert result.rules[0]["id"] == "cycles"
    assert result.contract is not None
    rules = result.contract["rules"]
    assert isinstance(rules, list)
    assert rules[0]["value"]["head"]["provenance"] == node["rules"][0]["provenance"]


def test_real_core_refuses_invalid_node(tmp_path: Path, core_binary: Path) -> None:
    node = {
        "schema": "archkeel-contract-5",
        "id": "shop",
        "responsibilities": [],
        "forbidden_responsibilities": [],
        "rules": None,
    }
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    with pytest.raises(core_target.TargetRefused) as refused:
        core_target.read_contract(tmp_path.resolve(), core_binary)
    assert refused.value.issues[0]["kind"] == "invalid_node"


def test_new_reader_rejects_old_response_version(
    tmp_path: Path, core_binary: Path, monkeypatch
) -> None:
    node = {
        "schema": "archkeel-contract-5",
        "id": "shop",
        "responsibilities": [],
        "forbidden_responsibilities": [],
    }
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    exchange = core_target.exchange

    def old_response(*args, **kwargs):
        raw, status = exchange(*args, **kwargs)
        document = json.loads(raw)
        document["schema_version"] = "archkeel-core-contract-1"
        return json.dumps(document).encode(), status

    monkeypatch.setattr(core_target, "exchange", old_response)
    with pytest.raises(CoreError, match="schema version 'archkeel-core-contract-1'"):
        core_target.read_contract(tmp_path.resolve(), core_binary)


def test_contract_decoder_covers_schema_properties() -> None:
    path = Path(__file__).parents[1] / "schema/archkeel-core-contract-2.schema.json"
    schema = json.loads(path.read_text())
    # `core_contract.py` reads these two for the edit flow; the Target publisher needs neither.
    writer_only = {"document_revision", "document_revision_error"}
    assert set(schema["properties"]) - writer_only == {
        field.name for field in fields(core_target.ContractResult)
    } | {"schema_version", "outcome", "issues"}
    for name in (
        "Component",
        "Require",
        "LayerOrder",
        "ScanSummary",
        "Issue",
        "RuleSummary",
        "DeclarationSummary",
        "PremiseSummary",
    ):
        property_name = {"Component": "components", "LayerOrder": "layers"}.get(name)
        definition = (
            schema["properties"][property_name]["items"]["$ref"].split("/")[-1]
            if property_name
            else name
        )
        schema_props = set(schema["$defs"][definition]["properties"])
        hint_props = set(get_type_hints(vars(core_target)[name]))
        extra = {"granted_operations", "type_bindings"} if name == "Require" else set()
        assert schema_props <= hint_props and hint_props - schema_props <= extra
    assert set(schema["$defs"]["Revision"]["properties"]) == {
        field.name for field in fields(ContractRevision)
    }


def test_contract_result_rejects_repeated_json_keys(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setattr(core_target, "confirm", lambda _: None)
    monkeypatch.setattr(
        core_target,
        "exchange",
        lambda *_, **__: (b'{"outcome":"refused","outcome":"completed"}', 0),
    )
    with pytest.raises(CoreError, match="repeats the key"):
        core_target.read_contract(tmp_path, Path("/core"))


def test_contract_reader_rejects_a_32_mib_digest(tmp_path: Path, monkeypatch) -> None:
    document = {
        "schema_version": "archkeel-core-contract-2",
        "outcome": "completed",
        "contract_schema": None,
        "contract": None,
        "git_head": None,
        "dirty": None,
        "declarations": None,
        "revision": {"digest": "a" * (32 << 20), "files": {}},
        "issues": [],
        "components": [],
        "requires": [],
        "layers": [],
        "rules": [],
    }
    data = json.dumps(document).encode()
    monkeypatch.setattr(core_target, "confirm", lambda _: None)
    monkeypatch.setattr(core_target, "exchange", lambda *_, **__: (data, 0))
    with pytest.raises(CoreError, match="limit|invalid revision digest"):
        core_target.read_contract(tmp_path, Path("/core"))


@pytest.mark.parametrize("digest", ["a" * 63, "g" * 64, "A" * 64])
def test_contract_reader_rejects_invalid_digests(tmp_path: Path, monkeypatch, digest: str) -> None:
    document = {
        "schema_version": "archkeel-core-contract-2",
        "outcome": "completed",
        "contract_schema": None,
        "contract": None,
        "git_head": None,
        "dirty": None,
        "declarations": None,
        "revision": {"digest": digest, "files": {}},
        "issues": [],
        "components": [],
        "requires": [],
        "layers": [],
        "rules": [],
    }
    monkeypatch.setattr(core_target, "confirm", lambda _: None)
    monkeypatch.setattr(
        core_target, "exchange", lambda *_, **__: (json.dumps(document).encode(), 0)
    )
    with pytest.raises(CoreError, match="invalid revision digest"):
        core_target.read_contract(tmp_path, Path("/core"))


@pytest.mark.skipif(sys.platform == "win32", reason="executable test script uses a POSIX shebang")
@pytest.mark.parametrize("kind", ["large_digest", "large_response"])
def test_oversized_core_result_is_refused_without_artifact(tmp_path, monkeypatch, capsys, kind):
    root = tmp_path / "project"
    root.mkdir()
    cache = tmp_path / "cache"
    binary = tmp_path / "core"
    if kind == "large_digest":
        body = (
            "doc={'schema_version':'archkeel-core-contract-2','outcome':'completed','revision':{'digest':'a'*(32<<20),'files':{}},"
            "'contract':None,'contract_schema':None,'git_head':None,'dirty':None,"
            "'declarations':None,'issues':[],'components':[],'requires':[],'layers':[],'rules':[]}\n"
            "sys.stdout.write(json.dumps(doc))\n"
        )
    else:
        body = "sys.stdout.buffer.write(b'x'*((64<<20)+1))\n"
    binary.write_text(f"#!{sys.executable}\nimport json, sys\nsys.stdin.read()\n{body}")
    binary.chmod(0o755)
    monkeypatch.setenv("XDG_CACHE_HOME", str(cache))
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    assert core_only.run(["studio", "--target", "--root", str(root), "--json"]) == 2
    result = json.loads(capsys.readouterr().out)
    assert result["refusal"]["kind"] == "core_error", result["refusal"]
    expected = "invalid revision digest" if kind == "large_digest" else "limit"
    assert expected in result["refusal"]["message"]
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
    response = {
        "schema_version": "archkeel-core-contract-2",
        "outcome": "refused",
        "contract_schema": None,
        "contract": None,
        "revision": None,
        "git_head": None,
        "dirty": None,
        "issues": [issue],
        "components": [],
        "requires": [],
        "layers": [],
        "rules": [],
        "declarations": None,
    }

    def exchange(_binary, command, payload, **kwargs):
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
    assert [request["mode"] for _, request in request_log] == ["contract_v2"]
