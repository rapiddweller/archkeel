# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish written JVM calls as observations that change no verdict.

java-analyzer names the target of a Java call (AD-4465). An edit inside a body names its method.
"""

import json
import sqlite3
import subprocess
import zipfile
from contextlib import ExitStack, closing
from pathlib import Path

import pytest
from corpus_support import commit_tree

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.code.operations import open_code_tools

# `this.stock` is not declared; no step reads a Kotlin call.
UNREAD = {
    "java": "java-analyzer names no target",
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
def test_written_calls_link_to_their_target_and_change_no_verdict(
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
        found = api.code_search("", scope="calls", answer="complete")
        rows = found["items"]
        assert [row["line"] for row in rows] == [5, 6], rows
        # javac selects `Order.run()` for `next.run()` at line 6. Kotlin calls are never linked.
        linked = {6: method["id"]} if language == "java" else {}
        for row in rows:
            assert row["caller"] == method["id"], row
            if row["line"] in linked:
                assert row["resolution"] == "source_candidate", row
                assert row["callee"] == linked[row["line"]], row
                assert row["reason"] == "java-analyzer names this target; navigation only"
            else:
                assert row["resolution"] == "unresolved", row
                assert row["callee"] is None, row
                assert row["reason"] == UNREAD[language], row
        if language == "java":
            items = api.call_paths(method["id"], found["snapshot"])["items"]
            (caller,) = [item for item in items if item["role"] == "caller"]
            (step,) = caller["calls"]
            assert step["binding"]["kind"] == "analyzer", step
            assert step["binding"]["producer"].startswith("java-analyzer 34a3df3bdcff with"), step


@pytest.mark.parametrize("image", ["damaged", "newer"])
def test_an_unreadable_jdk_keeps_the_definitions_and_marks_the_links(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, image: str
) -> None:
    home = tmp_path / "jdk"
    (home / "lib").mkdir(parents=True)
    (home / "release").write_text('JAVA_VERSION="99"\n')
    if image == "damaged":
        (home / "lib/modules").write_bytes(bytes.fromhex("dadafeca") + b"cut")
    else:
        # The class version is 200, and the first constant has the unknown kind 99.
        with zipfile.ZipFile(home / "lib/rt.jar", "w") as jar:
            jar.writestr("java/lang/Object.class", bytes.fromhex("cafebabe000000c8000263"))
    monkeypatch.setenv("JAVA_HOME", str(home))
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "calls"
    text = "class A {\nvoid m(Object o) {}\nvoid m(String s) {}\nvoid n() { m(this); n(); }\n}"
    project(root, "java", text)
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        found = api.code_search("", scope="calls", answer="complete")
        names = [row["name"].rpartition(".")[2] for row in api.code_search("A")["items"]]
        assert sorted(names) == ["A", "m", "m", "n"], names
        assert {row["expression"]: row["reason"] for row in found["items"]} == {
            "m": "candidate: no JDK found, and the class has several methods of this name",
            "n": "java-analyzer names this target; navigation only",
        }
        assert f"Cannot read the JDK image {home / 'lib'}" in str(found)


@pytest.mark.parametrize("named", [False, True], ids=["unset", "JAVA_HOME"])
def test_the_project_never_supplies_the_jdk(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, named: bool
) -> None:
    root = tmp_path / "calls"
    planted = root / "C:/Program Files/Java/probe"
    (planted / "lib").mkdir(parents=True)
    (planted / "release").write_text('JAVA_VERSION="9999"\n')
    (planted / "lib/modules").write_bytes(b"planted")
    (root / ".gitignore").write_text("C:/\n")
    if named:
        monkeypatch.setenv("JAVA_HOME", str(planted))
    else:
        monkeypatch.delenv("JAVA_HOME", raising=False)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.chdir(root)
    project(root, "java", SOURCES["java"])
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        found = api.code_search("", scope="calls", answer="complete")
        assert len(found["items"]) == 2
        # A selected planted image cannot be read, and the coverage names it.
        assert "Program Files" not in str(found)


def test_a_repaired_jdk_of_the_same_size_gives_a_new_index(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    image = tmp_path / "jdk/lib/rt.jar"
    image.parent.mkdir(parents=True)
    with zipfile.ZipFile(image, "w") as jar:
        for name, parent in (("Object", ""), ("String", "java/lang/Object")):
            jar.writestr(f"java/lang/{name}.class", class_file(f"java/lang/{name}", parent))
    good = image.read_bytes()
    image.write_bytes(bytes(len(good)))
    monkeypatch.setenv("JAVA_HOME", str(tmp_path / "jdk"))
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "calls"
    text = 'class A {\nvoid m(Object o) {}\nvoid m(String s) {}\nvoid n() { m("s"); }\n}'
    project(root, "java", text)

    def reason() -> str:
        with ExitStack() as lease:
            api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
            (row,) = api.code_search("", scope="calls", answer="complete")["items"]
            return str(row["reason"])

    assert reason().startswith("candidate: no JDK found")
    image.write_bytes(good)
    assert reason() == "java-analyzer names this target; navigation only"


def class_file(name: str, parent: str) -> bytes:
    """Return a public class without members. An empty parent is the root class."""
    pool = b"".join(
        bytes([7, 0, index, 1, 0, len(text)]) + text.encode()
        for index, text in ((2, name), (4, parent or "x"))
    )
    head = bytes.fromhex("cafebabe000000340005") + pool
    return head + bytes([0, 0x21, 0, 1, 0, 3 if parent else 0]) + bytes(8)


def test_a_failed_worker_leaves_the_calls_open_and_changes_no_verdict(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    home = tmp_path / "jdk"
    (home / "lib").mkdir(parents=True)
    with zipfile.ZipFile(home / "lib/rt.jar", "w") as jar:
        for name, parent in (("Object", ""), ("String", "java/lang/Object")):
            entry = zipfile.ZipInfo(f"java/lang/{name}.class")
            jar.writestr(entry, class_file(f"java/lang/{name}", parent))
            # The worker reserves the stated size for a class that it loads, and it stops.
            entry.file_size = 1 << 62
    monkeypatch.setenv("JAVA_HOME", str(home))
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "calls"
    text = 'class A {\nvoid m(Object o) {}\nvoid m(String s) {}\nvoid n() { m("s"); }\n}'
    project(root, "java", text)
    base, _ = publish(release_core, root, tmp_path / "without", code_index=False)
    indexed_base, calls = publish(release_core, root, tmp_path / "with", code_index=True)
    assert calls == 1
    assert indexed_base == base
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        found = api.code_search("", scope="calls", answer="complete")
        (row,) = found["items"]
        assert (row["resolution"], row["callee"]) == ("unresolved", None), row
        assert row["reason"] == "the call resolver gave no answer"
        assert "Java navigation failed: " in str(found)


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
