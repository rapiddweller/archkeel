# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Exact symbol search and cursor order in Explorer."""

import json
import sqlite3
from pathlib import Path

import pytest
from corpus_support import commit_tree
from studio_dataset import _new_studio_store

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.native_scan import SCAN_PROTOCOL, exchange
from archkeel.explorer.publish.current_store import current_store
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.records.locations import location_reference
from archkeel.explorer.source.call_evidence import DefinitionQuery, definition, read_definitions


def test_language_search_uses_published_modules_in_scope(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = tmp_path / "search.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,body) VALUES (?,?,?,?,?,'{}')",
            [
                ("part:service", "Service", "part", "system", None),
                ("component:A", "A", "component", "part:service", "service"),
                ("component:B", "B", "component", "system", None),
            ],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,language,body) "
            "VALUES (?,?,'module',?,?,?,'{}')",
            [
                ("module:a", "a", "component:A", "a.src", "python"),
                ("module:b", "b", "component:B", "b.src", "python"),
                ("module:c", "c", "component:A", "c.py", None),
                ("module:d", "d", "component:A", "d.src", "typescript"),
            ],
        )
    args = {"text": "Python"}
    page = query(snapshot, tmp_path, "search", args)
    assert [row["name"] for row in page["items"]] == ["a", "b"]
    cursor = query(snapshot, tmp_path, "search", dict(args, limit=1))["next_cursor"]
    for changed in (dict(args, parent="component:A"), {"text": "a"}):
        with pytest.raises(ValueError, match="cursor"):
            query(snapshot, tmp_path, "search", dict(changed, cursor=cursor))
    with pytest.raises(ValueError, match="cursor"):
        query(snapshot, tmp_path, "search", dict(args, cursor=cursor + "-unknown"))
    system = query(snapshot, tmp_path, "search", dict(args, parent="system"))
    assert system["items"] == page["items"]
    scoped = query(snapshot, tmp_path, "search", dict(args, parent="component:A"))
    assert [row["name"] for row in scoped["items"]] == ["a"]
    assert not query(snapshot, tmp_path, "search", {"text": "script"})["items"]


@pytest.fixture(scope="module")
def published_search(
    release_core: Path, tmp_path_factory: pytest.TempPathFactory
) -> tuple[Path, Path, dict]:
    folder = tmp_path_factory.mktemp("search")
    root = folder / "project"
    root.mkdir()
    (root / "archkeel.toml").write_text("[scan]\nlanguage='python'\nroots=['.']\nnamespace=''\n")
    (root / "pkg.py").write_text(
        "def makeStore():\n    pass\n\ndef Store():\n    return 1\n\ndef StoreTest():\n    pass\n"
    )
    commit_tree(root)
    project = ProjectRoot.of(root, None)
    snapshot = current_store(
        project, release_core, discovery=True, cache=folder / "cache"
    ).base_path
    raw, exit_code = exchange(
        str(release_core),
        "scan",
        json.dumps(
            {
                "protocol": SCAN_PROTOCOL,
                "mode": "discovery",
                "root": str(root.resolve()),
                "config": project.config,
                "explorer": True,
                "topology": True,
            }
        ).encode(),
    )
    assert exit_code == 0
    return root, snapshot, json.loads(raw)["frame"]


@pytest.mark.parametrize("text", ["Store", "store"])
def test_exact_symbol_precedes_substrings_across_search_pages(published_search, text: str) -> None:
    root, snapshot, _ = published_search
    cursor = ""
    names = []
    for _ in range(3):
        page = query(snapshot, root, "search", {"text": text, "limit": 1, "cursor": cursor})
        [row] = page["items"]
        names.append(row["display_name"])
        cursor = page["next_cursor"]
    assert names[0] == "Store"
    assert set(names[1:]) == {"makeStore", "StoreTest"}
    assert cursor is None


def test_search_keeps_the_evidence_id_span_and_name_of_one_declaration(published_search) -> None:
    root, snapshot, frame = published_search
    symbol = next(
        symbol
        for part in frame["explorer"]
        for symbol in part["symbols"]
        if symbol.get("qualified_name") == "pkg.Store"
    )
    [evidence_id] = symbol["evidence_ids"]
    span = frame["locations"][evidence_id]
    assert span == {"path": "pkg.py", "line": 4, "end_line": 5, "column": 0}
    [row] = query(snapshot, root, "search", {"id": f"definition:{symbol['id']}"})["items"]
    assert row["name"] == row["qualified_name"] == "pkg.Store"
    assert row["display_name"] == "Store"
    assert row["evidence_ids"] == [evidence_id]
    assert row["declaration_evidence"] == [
        dict(span, evidence_id=evidence_id, reference=location_reference("pkg.py", 4))
    ]


def test_call_target_keeps_its_column_and_line_link(tmp_path: Path, release_core: Path) -> None:
    root = tmp_path / "project"
    (root / "src").mkdir(parents=True)
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage="typescript"\nroots=["src"]\nnamespace="app"\ntsconfig="tsconfig.json"\n'
    )
    (root / "tsconfig.json").write_text('{"include":["src/**/*.ts"]}')
    (root / "src/from.ts").write_text("export const seed = () => () => 1;\n")
    (root / "src/use.ts").write_text(
        'import { seed } from "./from";\nexport function use() { seed(); }\n'
    )
    commit_tree(root)
    store = current_store(
        ProjectRoot.of(root, None),
        release_core,
        discovery=True,
        code_layer=True,
        cache=tmp_path / "cache",
    )
    assert store.code_path is not None
    link = location_reference("src/from.ts", 1)
    with sqlite3.connect(store.base_path) as db:
        db.execute("ATTACH ? AS code", (str(store.code_path),))
        [(target, column)] = db.execute(
            "SELECT e.id, l.col FROM code.code_relation r JOIN element e ON r.target=e.id "
            "JOIN location l ON l.loc_id=e.source_loc_id "
            "WHERE r.kind='call' AND e.name LIKE '%.seed'"
        )
        assert column == 20
        rows = read_definitions(db, DefinitionQuery("seed"))["items"]
        assert {row["column"] for row in rows} == {20, 26}
        assert {row["reference"] for row in rows} == {link}
        owner = definition(db, target)
        assert owner is not None
        place = owner["location"]
        assert isinstance(place, dict) and place["column"] == 20
    [hit] = query(store.base_path, root, "search", {"id": target})["items"]
    assert hit["source"] == hit["declaration_evidence"][0]["reference"] == link
