# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT

import hashlib
import importlib.util
import sqlite3
from collections.abc import Iterator
from pathlib import Path

import pytest

from archkeel.explorer.query.dispatch import populate
from archkeel.explorer.source.files import check_index_coverage, search_code

needs_regex = pytest.mark.skipif(
    importlib.util.find_spec("regex") is None, reason="Install the MCP extra for text search."
)


@pytest.fixture
def project(tmp_path: Path) -> Iterator[sqlite3.Connection]:
    texts = {
        "src/test.py": b"def test_text():\r\n    run('Foo.bar(')\r\n",
        "src/empty.py": b"",
        "README.md": "intro\nü 😀 Foo.bar( foo.bar(\nend".encode(),
        "test.toml": b"# Foo.bar(\n",
        "binary": b"\x00Foo.bar(",
        "bad.txt": b"\xffFoo.bar(",
    }
    for path, data in texts.items():
        dest = tmp_path / path
        dest.parent.mkdir(exist_ok=True)
        dest.write_bytes(data)
    digests = {key: hashlib.sha256(data).hexdigest() for key, data in texts.items()}
    files = [
        {"module": "test", "path": "src/test.py", "id": "test"},
        {"module": "empty", "path": "src/empty.py", "id": "empty"},
    ]
    doc = {
        "version": 1,
        "observed_only": True,
        "code_index": True,
        "components": [],
        "modules": [],
        "edges": [],
        "explorer": [
            {
                "part": "pkg",
                "language": "python",
                "files": files,
                "imports": [],
                "symbols": [
                    {
                        "id": "a",
                        "module": "test",
                        "qualified_name": "test.test_text",
                        "kind": "function",
                        "is_test": True,
                        "evidence_ids": ["def"],
                    }
                ],
                "calls": [
                    {
                        "id": "call",
                        "source_definition_id": "a",
                        "expression": "run",
                        "status": "unknown",
                        "targets": [],
                        "evidence_ids": ["site"],
                    }
                ],
            }
        ],
        "coverage": [
            {
                "part": "pkg",
                "states": {"source": "complete", "source_calls": "complete"},
                "selected_files": [file["path"] for file in files],
            }
        ],
        "locations": {
            "def": {"path": "src/test.py", "line": 1, "end_line": 2},
            "site": {"path": "src/test.py", "line": 2, "column": 5},
        },
        "collection_gaps": [
            {
                "id": "g",
                "part": "pkg",
                "kind": "source_resolution_gap",
                "evidence": ["site"],
                "reason": "missing target",
            }
        ],
    }
    db = sqlite3.connect(":memory:")
    db.row_factory = sqlite3.Row
    populate(db, doc, tmp_path, file_digests=digests)
    yield db
    db.close()


def test_coverage_keeps_empty_file_and_call_gap(
    project: sqlite3.Connection, tmp_path: Path
) -> None:
    answer = check_index_coverage(project, tmp_path, ["absent.py", "src/test.py"], ["src"])
    absent, empty, test = answer["items"]
    assert absent["status"] == "missing"
    assert empty["path"] == "src/empty.py" and empty["definitions"] == 0
    assert empty["status"] == "indexed"
    assert test["status"] == "partial" and test["part"] == "pkg"
    assert (test["tests"], test["calls"], test["unlinked_calls"]) == (1, 1, 1)
    assert test["gaps"][0]["line"] == 2 and test["gaps"][0]["reason"] == "missing target"
    assert len(check_index_coverage(project, tmp_path, [], [])["items"]) == 6


@needs_regex
def test_search_non_code_unicode_and_crlf(project: sqlite3.Connection, tmp_path: Path) -> None:
    result = search_code(project, tmp_path, "Foo.bar(", False, [], "", False, 1)
    one, two, code, config = result["items"]
    assert one["path"] == "README.md" and one["line"] == 2
    assert (one["column"], two["column"]) == (5, 14)
    assert one["context"] == ["intro", "ü 😀 Foo.bar( foo.bar(", "end"]
    assert code["text"] == "    run('Foo.bar(')"
    assert code["symbol"]["name"] == "test.test_text"
    assert config["path"] == "test.toml"
    assert result["skipped"] == {"binary": 1, "invalid_utf8": 1}
    scoped = search_code(project, tmp_path, r"Fo+.bar\(", True, ["src"], "*.py", True, 0)
    assert [row["path"] for row in scoped["items"]] == ["src/test.py"]


@needs_regex
def test_stale_content_and_invalid_queries_are_rejected(
    project: sqlite3.Connection, tmp_path: Path
) -> None:
    (tmp_path / "README.md").write_text("private change")
    with pytest.raises(ValueError, match="changed"):
        search_code(project, tmp_path, "private", False, [], "", True, 0)
    with pytest.raises(ValueError, match="regular expression"):
        search_code(project, tmp_path, "(", True, [], "", True, 0)
    with pytest.raises(ValueError, match="path"):
        check_index_coverage(project, tmp_path, ["../outside"], [])


@needs_regex
def test_replaced_link_cannot_expand_scope(project: sqlite3.Connection, tmp_path: Path) -> None:
    original = tmp_path / "README.md"
    original.rename(tmp_path / "outside")
    original.symlink_to(tmp_path / "outside")
    with pytest.raises(ValueError):
        search_code(project, tmp_path, "intro", False, [], "", True, 0)


def test_unknown_capabilities_and_unlocated_gap(tmp_path: Path) -> None:
    doc = {
        "version": 1,
        "observed_only": True,
        "code_index": True,
        "components": [],
        "modules": [],
        "edges": [],
        "explorer": [
            {
                "part": None,
                "language": "python",
                "files": [{"module": "a", "path": "a.py"}],
                "imports": [],
                "symbols": [],
            }
        ],
        "coverage": [{"part": None, "states": None, "selected_files": ["a.py", "missing.py"]}],
        "collection_gaps": [
            {"id": "unknown", "kind": "unsupported", "evidence": [], "reason": "unlocated"}
        ],
    }
    db = sqlite3.connect(":memory:")
    try:
        populate(db, doc, tmp_path, file_digests={"a.py": "0" * 64, "missing.py": "missing"})
        answer = check_index_coverage(db, tmp_path, [], [])
    finally:
        db.close()
    unknown, missing = answer["items"]
    assert unknown["status"] == "unknown"
    assert unknown["calls"] is None
    assert answer["unlocated_gaps"] == 1
    assert missing["status"] == "missing" and missing["digest"] is None


@needs_regex
def test_search_returns_omissions_and_bounds_hits(
    project: sqlite3.Connection, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    from archkeel.explorer.source import files as explorer_files

    monkeypatch.setattr(explorer_files, "_MAX_HITS", 1)
    result = search_code(project, tmp_path, "foo", False, ["README.md"], "", False, 0)
    assert result["truncated"] and len(result["items"]) == 1
    monkeypatch.setattr(explorer_files, "_SEARCH_BYTES", 8)
    result = search_code(project, tmp_path, "nothing", False, ["README.md"], "", True, 0)
    assert result["skipped"] == {"size_limit": 1}
    assert result["omitted"] == [{"path": "README.md", "reason": "size_limit"}]
    assert result["searched_files"] == 0


@needs_regex
def test_text_before_a_callback_is_not_inside_it(
    project: sqlite3.Connection, tmp_path: Path
) -> None:
    project.execute(
        "UPDATE element SET body=json_set(body,'$.declaration_evidence[0].column',9) "
        "WHERE kind='function'"
    )
    (hit,) = search_code(project, tmp_path, "def ", False, ["src"], "", True, 0)["items"]
    assert "symbol" not in hit


def test_digest_is_required_before_any_source_access(tmp_path: Path) -> None:
    from archkeel.explorer.source.files import read_snapshot_bytes

    assert read_snapshot_bytes(tmp_path, "absent", None) is None
    assert read_snapshot_bytes(tmp_path, "link", "link:outside") is None
    source = tmp_path / "source"
    source.write_bytes(b"old")
    receipt = hashlib.sha256(b"old").hexdigest()
    assert read_snapshot_bytes(tmp_path, "source", receipt) == b"old"
    source.write_bytes(b"new")
    with pytest.raises(ValueError, match="changed"):
        read_snapshot_bytes(tmp_path, "source", receipt)


@needs_regex
def test_regex_ignores_phantom_line_after_terminal_newline(
    project: sqlite3.Connection, tmp_path: Path
) -> None:
    result = search_code(project, tmp_path, "^$", True, ["src", "test.toml"], "", True, 0)
    assert result["items"] == []
