# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Field evidence is linked only to its own observed file and line."""

import hashlib
import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import urlencode
from urllib.request import urlopen

import pytest
from studio_dataset import _new_studio_store

from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT
from archkeel.explorer.http.server import _ROUTES, _ExplorerServer
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.records.locations import location_reference


def _field_snapshot(path: Path, schema: str, source: Path, language: str) -> None:
    with source.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    with sqlite3.connect(path) as db:
        _new_studio_store(db, schema, source.parent, verified=True)
        db.execute(
            "INSERT INTO source_file(file_id,path,digest) VALUES (1,?,?)",
            (source.name, digest),
        )
        class_ref, field_ref = (location_reference(source.name, line) for line in (1, 2))
        db.executemany(
            "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (?,?,1,?)",
            [(1, class_ref, 1), (2, field_ref, 2)],
        )
        attributes = [
            {
                "definition_id": "FIELD-1",
                "name": "field",
                "evidence_ids": ["field-site"],
                "declaration_evidence": [
                    {
                        "evidence_id": "field-site",
                        "path": source.name,
                        "line": 2,
                        "reference": field_ref,
                    }
                ],
            }
        ]
        db.execute(
            "INSERT INTO element(id,name,kind,parent,part,language,path,fact_id,"
            "source_loc_id,body) "
            "VALUES (?,?,'module','system','main',?,?,?,1,'{}')",
            ('module@["main","sample"]', "sample", language, source.name, "FILE-1"),
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,part,language,fact_id,source_loc_id,body) "
            "VALUES (?,?,'class',?,'main',?,'DEF-1',1,?)",
            (
                'definition@["main","DEF-1"]',
                "sample.Sample",
                'module@["main","sample"]',
                language,
                json.dumps(
                    {"module": "sample", "attributes": attributes, "evidence_ids": ["class-site"]}
                ),
            ),
        )


@pytest.mark.parametrize("language", ["python", "rust", "typescript"])
def test_field_source_uses_the_recorded_evidence(
    tmp_path: Path, language: str, native_schema: str
) -> None:
    source = tmp_path / "sample.txt"
    source.write_text("class Sample\n  field\n", encoding="utf-8")
    snapshot = tmp_path / "snapshot.sqlite"
    _field_snapshot(snapshot, native_schema, source, language)
    row = query(snapshot, tmp_path, "search", {"id": 'definition@["main","DEF-1"]'})["items"][0]
    result = row["attributes"][0]["declaration_evidence"][0]
    assert (result["evidence_id"], result["path"], result["line"]) == (
        "field-site",
        "sample.txt",
        2,
    )
    assert query(snapshot, tmp_path, "source", {"reference": result["reference"], "start": 2})[
        "lines"
    ] == ["  field"]
    source.write_text("class Sample\n  changed\n", encoding="utf-8")
    with pytest.raises(ValueError, match="changed"):
        query(snapshot, tmp_path, "source", {"reference": result["reference"]})
    newer = tmp_path / "newer.sqlite"
    _field_snapshot(newer, native_schema, source, language)
    assets = tmp_path / "assets"
    for name, _ in _ROUTES.values():
        path = assets / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.touch()
    with _ExplorerServer(snapshot, tmp_path, 0, assets_dir=assets) as server:
        with ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                server.state.snapshot = newer
                args = urlencode({"reference": result["reference"], "snapshot": snapshot.stem})
                with pytest.raises(HTTPError) as error:
                    urlopen(f"http://127.0.0.1:{server.server_port}/api/v1/source?{args}")
                assert error.value.code == 409
            finally:
                server.shutdown()
                running.result(timeout=5)


def test_class_members_use_definition_ids_and_keep_inventory_coverage(
    tmp_path: Path, native_schema: str
) -> None:
    (tmp_path / "m.py").write_text("class A:\n    x: int\n    def work(self): pass\n")
    symbol = {"module": "m", "evidence_ids": ["class"]}
    a = dict(
        symbol,
        id="a",
        kind="class",
        qualified_name="m.A",
        attributes=[
            {"definition_id": "ax", "name": "x", "annotation": "int", "evidence_ids": ["field"]}
        ],
        member_inventories=[
            {"kind": "attribute", "status": "complete", "definition_ids": ["ax"]},
            {"kind": "method", "status": "partial", "definition_ids": ["aw"]},
        ],
    )
    symbols = [
        a,
        dict(
            symbol,
            id="aw",
            kind="function",
            qualified_name="m.A.work",
            lexical_parent_id="a",
            method_kind="instance",
            parameters=[
                {
                    "name": "value",
                    "kind": "positional",
                    "annotation": "int",
                    "default": None,
                    "default_known": True,
                }
            ],
            returns="str",
            annotation=None,
            signature_complete=True,
        ),
        dict(symbol, id="b", kind="class", qualified_name="m.B"),
        dict(symbol, id="bw", kind="method", qualified_name="m.B.work", lexical_parent_id="b"),
    ]
    path = tmp_path / "sample.sqlite"
    with sqlite3.connect(path) as db:
        db.executescript(native_schema)
        db.execute(
            "INSERT INTO snapshot_meta"
            "(format_version,layer,artifact_kind,evidence_key,decision_key,root,complete) "
            "VALUES (?,'base','verification','tree','contract',?,1)",
            (CURRENT_STORE_FORMAT, str(tmp_path.resolve())),
        )
        db.execute("INSERT INTO source_file(file_id,path) VALUES (1,'m.py')")
        db.executemany(
            "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (?,?,1,?)",
            [(1, "class", 1), (2, "field", 2)],
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('module:m','m','module','system','{}')"
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,fact_id,source_loc_id,body) "
            "VALUES (?,?,?,?,?,1,?)",
            [
                (
                    f"definition:{symbol['id']}",
                    symbol["qualified_name"],
                    symbol["kind"],
                    parent,
                    symbol["id"],
                    json.dumps(symbol),
                )
                for symbol, parent in zip(
                    symbols,
                    ("module:m", "definition:a", "module:m", "definition:b"),
                    strict=True,
                )
            ],
        )
    classes = query(path, tmp_path, "children", {"parent": "module:m"})["items"]
    assert [row["id"] for row in classes] == ["definition:a", "definition:b"]
    assert classes[0]["member_inventories"] == a["member_inventories"]
    assert "member_coverage" not in classes[0]
    [method] = query(path, tmp_path, "children", {"parent": "definition:a"})["items"]
    assert (method["id"], method["kind"], method["method_kind"]) == (
        "definition:aw",
        "function",
        "instance",
    )
    assert classes[0]["attributes"] == a["attributes"]
    assert method["parameters"] == symbols[1]["parameters"]
    assert method["returns"] == "str"
    assert method["annotation"] is None
    assert method["signature_complete"] is True
    [unknown_annotation] = query(path, tmp_path, "children", {"parent": "definition:b"})["items"]
    assert "annotation" not in unknown_annotation
