# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish written JVM calls as observations that change no verdict.

A Java call links only when its written names select one declaration (AD-4465). An edit inside a
body names its method.
"""

import json
import sqlite3
import subprocess
from contextlib import ExitStack, closing
from pathlib import Path

import pytest
from corpus_support import commit_tree

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.code.operations import open_code_tools

# The Java link step does not read `this.stock`; no step reads a Kotlin call.
UNREAD = {
    "java": "the receiver is an expression, a variable or super; its type is not read",
    "kotlin": "no call resolver ran",
}
SOURCES = {
    "java": "class Order {\nOrder next;\nvoid run() {\nthis.stock.reserve();\nnext.run();\n}\n}",
    "kotlin": "class Order {\nval next = 1\nfun run() {\nshop.stock.reserve()\nrun()\n}\n}",
}


def project(root: Path, language: str, source: str) -> None:
    name = "Order.kt" if language == "kotlin" else "Order.java"
    (root / "src").mkdir(parents=True)
    (root / "src" / name).write_text(f"package shop;\n{source}\n", encoding="utf-8")
    (root / "archkeel.toml").write_text(
        f'[scan]\nlanguage = "{language}"\nroots = ["src"]\nnamespace = "shop"\n', encoding="utf-8"
    )
    contract = {
        "schema": "archkeel-contract-6",
        "id": "shop",
        "decided_by": "architect",
        "responsibilities": ["Process orders."],
        "modules": ["shop.Order"],
        "rules": [
            {
                "id": "FILE-SIZE",
                "kind": "limit",
                "source": {"include": [f"src/{name}"], "exclude": []},
                "metric": "physical_lines",
                "unit": "file",
                "max": 20,
                "rationale": "Bound source file length.",
                "provenance": ["archkeel.toml"],
                "decided_by": "architect",
            }
        ],
    }
    (root / ".archkeel.json").write_text(json.dumps(contract), encoding="utf-8")
    commit_tree(root)


def publish(core: Path, root: Path, cache: Path, code_index: bool) -> tuple[list[str], int]:
    """Return the Base store, verdicts included, and the number of call rows in the code store."""
    request = {
        "protocol": "archkeel-core-scan-2",
        "root": str(root),
        "config": "archkeel.toml",
        "discover_root": False,
        "mode": "verification",
        "code_index": code_index,
    }
    done = subprocess.run(
        [core, "scan", "--store", cache],
        input=json.dumps(request),
        capture_output=True,
        text=True,
        check=True,
    )
    receipt = json.loads(done.stdout)
    with closing(sqlite3.connect(receipt["store_path"])) as db:
        base = [line for line in db.iterdump() if 'INTO "snapshot_meta"' not in line]
    if not code_index:
        return base, 0
    with closing(sqlite3.connect(receipt["code_store"]["store_path"])) as db:
        (calls,) = db.execute("SELECT count(*) FROM code_relation WHERE kind='call'").fetchone()
    return base, calls


@pytest.mark.parametrize("language", ["java", "kotlin"])
def test_written_calls_link_only_by_written_names_and_change_no_verdict(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, language: str
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "calls"
    project(root, language, SOURCES[language])
    base, _ = publish(release_core, root, tmp_path / "without", code_index=False)
    indexed_base, calls = publish(release_core, root, tmp_path / "with", code_index=True)
    assert calls == 2
    assert indexed_base == base
    assert any("FILE-SIZE" in line for line in base)

    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        (method,) = [
            row for row in api.code_search("run")["items"] if row["name"].endswith(".Order.run")
        ]
        rows = api.code_search("", scope="calls")["items"]
        assert [row["line"] for row in rows] == [5, 6], rows
        # javac selects `Order.run()` for `next.run()` at line 6 by the written type of the field
        # `next` at line 3. Kotlin calls are never linked.
        linked = {6: method["id"]} if language == "java" else {}
        for row in rows:
            assert row["caller"] == method["id"], row
            if row["line"] in linked:
                assert row["resolution"] == "source_candidate", row
                assert row["callee"] == linked[row["line"]], row
                assert row["reason"] == "written type of the receiver variable; navigation only"
            else:
                assert row["resolution"] == "unresolved", row
                assert row["callee"] is None, row
                assert row["reason"] == UNREAD[language], row
        if language == "java":
            # A call search waits for the complete index, so it has a snapshot.
            snapshot = api.code_search("", scope="calls")["snapshot"]
            items = api.call_paths(method["id"], snapshot)["items"]
            (caller,) = [item for item in items if item["role"] == "caller"]
            (step,) = caller["calls"]
            # The link names its written place: the type `Order` of the field `next` at line 3.
            assert step["binding"]["kind"] == "written_name", step
            assert [place["line"] for place in step["written_place"]] == [3], step


EDITED = {
    "java": (
        "class Order {\n@Deprecated\nvoid run() {\n  int a = 1;\n}\n\nvoid go() {\n  run();\n}\n}",
        ("int a = 1;", "int a = 2;"),
    ),
    "kotlin": (
        "class Order {\nfun run() {\n  val a = 1\n}\n\nfun go() =\n  run()\n}\n"
        "fun top() {\n  Order()\n}",
        ("val a = 1", "val a = 2"),
    ),
}


@pytest.mark.parametrize("language", ["java", "kotlin"])
def test_an_edit_inside_a_body_names_its_method(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, language: str
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "calls"
    text, edit = EDITED[language]
    project(root, language, text)
    (path,) = (root / "src").iterdir()
    path.write_text(path.read_text().replace(*edit))
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        impact = api.change_impact(mode="local")
        named = {
            (r["symbol"]["name"].rpartition(".")[2], r["role"])
            for r in impact["items"]
            if "symbol" in r
        }
        # Java links `run()` in the same type. No step reads a Kotlin call.
        callers = {("go", "caller")} if language == "java" else set()
        assert named == {("run", "seed")} | callers, impact["items"]
        assert "changes_outside_recorded_definitions" not in str(impact)
