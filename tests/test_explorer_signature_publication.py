# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check that Explorer links only definitions in the same part of its snapshot."""

import json
import sqlite3
from pathlib import Path

from test_explorer_identity import _store

from archkeel.explorer.query.dispatch import query


def test_signature_links_require_a_published_definition(tmp_path: Path, native_schema: str) -> None:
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

    operation = {
        "parameters": [
            {"name": name, "shape": shape}
            for name, shape in [("t", present), ("f", unproven), ("b", builtin), ("n", name_only)]
        ],
        "returns_shape": result,
        "returns_error_index": 1,
    }
    snapshot = tmp_path / "sample.sqlite"
    link = 'definition@["core","RSDEF-type"]'
    with sqlite3.connect(snapshot) as db:
        _store(db, native_schema, root=tmp_path)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,body) VALUES (?,?,?,?,?,?)",
            [
                ('module@["core","m"]', "m", "module", "system", "core", "{}"),
                (
                    'definition@["core","RSDEF-fn"]',
                    "m.read",
                    "function",
                    'module@["core","m"]',
                    "core",
                    json.dumps(operation),
                ),
                (link, "m.T", "class", 'module@["core","m"]', "core", "{}"),
                (
                    'definition@["other","RSDEF-other"]',
                    "m.U",
                    "class",
                    'module@["other","m"]',
                    "other",
                    "{}",
                ),
            ],
        )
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
