# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Field evidence is linked only to its own observed file and line."""

import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import urlencode
from urllib.request import urlopen

import pytest
from store_fixture import _field_sources, populate, publish_snapshot

from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT
from archkeel.explorer.http.server import _ROUTES, _ExplorerServer
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.store import SnapshotIdentity


@pytest.mark.parametrize("language", ["python", "rust", "typescript"])
def test_field_source_uses_the_recorded_evidence(tmp_path: Path, language: str) -> None:
    source = tmp_path / "sample.txt"
    source.write_text("class Sample\n  field\n", encoding="utf-8")
    owner = {"kind": "observed", "id": "FILE-1"}
    field = {"definition_id": "FIELD-1", "name": "field", "evidence_ids": ["field-site"]}
    symbol = {
        "id": "DEF-1",
        "kind": "class",
        "qualified_name": "sample.Sample",
        "module": "sample",
        "module_file": owner,
        "evidence_ids": ["class-site"],
        "attributes": [field],
    }
    topology = {
        "version": 1,
        "components": [],
        "modules": [],
        "edges": [],
        "locations": {
            "class-site": {"path": "sample.txt", "line": 1},
            "field-site": {"path": "sample.txt", "line": 2},
        },
        "explorer": [
            {
                "language": language,
                "part": "main",
                "symbols": [symbol],
                "files": [{"id": "FILE-1", "module": "sample", "path": "sample.txt"}],
            }
        ],
    }
    snapshot = tmp_path / "snapshot.sqlite"
    publish_snapshot(
        snapshot,
        SnapshotIdentity("r", "c", "s"),
        lambda db: populate(db, topology, tmp_path),
        "partial",
    )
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
    publish_snapshot(
        newer,
        SnapshotIdentity("r2", "c", "s2"),
        lambda db: populate(db, topology, tmp_path),
        "partial",
    )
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


def test_ambiguous_missing_or_foreign_field_evidence_has_no_link() -> None:
    from collections import Counter

    body = {
        "module": "sample",
        "module_file": {"kind": "observed", "id": "FILE-1"},
        "evidence_ids": ["class"],
        "attributes": [
            {"definition_id": "ok", "name": "ok", "evidence_ids": ["site"]},
            {"definition_id": "missing", "name": "missing", "evidence_ids": ["missing"]},
            {"definition_id": "foreign", "name": "foreign", "evidence_ids": ["foreign"]},
            {"definition_id": "ambiguous", "name": "ambiguous", "evidence_ids": ["site", "other"]},
            {"definition_id": "duplicate", "name": "duplicate", "evidence_ids": ["site"]},
        ],
    }
    files = [{"id": "FILE-1", "module": "sample", "path": "sample.py"}]
    locations = {
        "class": {"path": "sample.py", "line": 1},
        "site": {"path": "sample.py", "line": 2},
        "other": {"path": "sample.py", "line": 3},
        "foreign": {"path": "other.py", "line": 1},
    }
    counts = Counter({"ok": 1, "missing": 1, "foreign": 1, "ambiguous": 1, "duplicate": 2})

    def ref(path: str, line: int) -> str:
        return f"{path}:{line}"

    fields = _field_sources(body, files, locations, counts, ref)["attributes"]
    assert fields[0]["declaration_evidence"][0]["reference"] == "sample.py:2"
    assert all("declaration_evidence" not in field for field in fields[1:])
    assert _field_sources(body, files + files, locations, counts, ref) == body
    assert _field_sources(
        body | {"module_file": {"kind": "ambiguous"}}, files, locations, counts, ref
    ) == body | {"module_file": {"kind": "ambiguous"}}
    assert _field_sources(body, files, {}, counts, ref) == body
    multiple = body | {"evidence_ids": ["class", "other"]}
    assert _field_sources(multiple, files, locations, counts, ref) == multiple
    missing_class = body | {"evidence_ids": ["absent"]}
    assert _field_sources(missing_class, files, locations, counts, ref) == missing_class
    wrong_module = [{"id": "FILE-1", "module": "other", "path": "sample.py"}]
    assert _field_sources(body, wrong_module, locations, counts, ref) == body


@pytest.mark.parametrize("line", [None, 0, -1, True, False, "1", 1.5, 2**31])
def test_invalid_field_line_never_creates_source_link(line: object) -> None:
    from collections import Counter

    body = {
        "module": "m",
        "module_file": {"kind": "observed", "id": "FILE-1"},
        "evidence_ids": ["class"],
        "attributes": [{"definition_id": "F", "name": "x", "evidence_ids": ["field"]}],
    }
    files = [{"id": "FILE-1", "module": "m", "path": "m.py"}]
    locations = {"class": {"path": "m.py", "line": 1}, "field": {"path": "m.py", "line": line}}
    result = _field_sources(body, files, locations, Counter({"F": 1}), lambda p, n: f"{p}:{n}")
    assert "declaration_evidence" not in result["attributes"][0]
    del locations["field"]["line"]
    result = _field_sources(body, files, locations, Counter({"F": 1}), lambda p, n: f"{p}:{n}")
    assert "declaration_evidence" not in result["attributes"][0]


@pytest.mark.parametrize("file_id", [None, "", "  "])
def test_missing_or_empty_file_identity_never_creates_source_link(file_id: object) -> None:
    from collections import Counter

    body = {
        "module": "m",
        "module_file": {"kind": "observed", "id": file_id},
        "evidence_ids": ["class"],
        "attributes": [{"definition_id": "F", "name": "x", "evidence_ids": ["field"]}],
    }
    files = [{"id": file_id, "module": "m", "path": "m.py"}]
    locations = {"class": {"path": "m.py", "line": 1}, "field": {"path": "m.py", "line": 2}}
    assert (
        _field_sources(body, files, locations, Counter({"F": 1}), lambda p, n: f"{p}:{n}") == body
    )
    del body["module_file"]["id"]
    del files[0]["id"]
    assert (
        _field_sources(body, files, locations, Counter({"F": 1}), lambda p, n: f"{p}:{n}") == body
    )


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
