# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check that Explorer links only definitions in the same part of its snapshot."""

from pathlib import Path

from store_fixture import populate, publish_snapshot

from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.store import SnapshotIdentity


def test_signature_links_require_a_published_definition(tmp_path: Path) -> None:
    def named(text: str, **binding: str) -> dict:
        return {"shape": "named", "text": text, "binding": binding}

    present = named("T", binding="defined", definition_id="RSDEF-type", target="m.T")
    missing = named("U", binding="defined", definition_id="RSDEF-other", target="m.U")
    name_only = named("T", binding="defined", target="m.T")
    head = named("Result", binding="imported", target="core::result::Result")
    builtin = named("bool", binding="builtin", target="bool")
    unproven = named("F", binding="unproven", cause="hidden")
    result = {
        "shape": "applied",
        "text": "Result<T, U>",
        "head": head,
        "args": [present, missing],
    }

    def part(scope: str, symbols: list[dict]) -> dict:
        return {
            "part": scope,
            "language": "rust",
            "files": [{"module": "m", "path": "m.rs"}],
            "symbols": symbols,
        }

    def symbol(fact: str, name: str, kind: str) -> dict:
        return {
            "id": fact,
            "kind": kind,
            "qualified_name": f"m.{name}",
            "module": "m",
            "evidence_ids": [],
        }

    operation = symbol("RSDEF-fn", "read", "function") | {
        "parameters": [
            {"name": name, "shape": shape}
            for name, shape in [("t", present), ("f", unproven), ("b", builtin), ("n", name_only)]
        ],
        "returns_shape": result,
        "returns_error_index": 1,
    }
    topology = {
        "version": 1,
        "components": [],
        "modules": [],
        "edges": [],
        "explorer": [
            part("core", [operation, symbol("RSDEF-type", "T", "class")]),
            part("other", [symbol("RSDEF-other", "U", "class")]),
        ],
    }
    snapshot = tmp_path / "cache" / "sample.sqlite"
    publish_snapshot(
        snapshot,
        SnapshotIdentity("rev", "contract", "tree"),
        lambda db: populate(db, topology, tmp_path),
        "partial",
    )
    link = 'definition@["core","RSDEF-type"]'
    for mode, args in (
        ("search", {"text": "read"}),
        ("children", {"parent": 'module@["core","m"]'}),
    ):
        row = next(
            item
            for item in query(snapshot, tmp_path, mode, args)["items"]
            if item["kind"] == "function"
        )
        linked = dict(present, binding=dict(present["binding"], definition_element=link))
        assert [parameter["shape"] for parameter in row["parameters"]] == [
            linked,
            unproven,
            builtin,
            name_only,
        ]
        assert row["returns_shape"] == dict(result, args=[linked, missing])
        assert row["returns_error_index"] == 1
    assert [row["id"] for row in query(snapshot, tmp_path, "search", {"id": link})["items"]] == [
        link,
    ]
