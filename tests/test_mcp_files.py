# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT

import hashlib
import json
import sqlite3
from collections.abc import Iterator
from pathlib import Path

import pytest

from archkeel.explorer.source.files import check_index_coverage, search_code


@pytest.fixture
def file_index(native_schemas: tuple[str, str]) -> Iterator[sqlite3.Connection]:
    base_schema, code_schema = native_schemas
    db = sqlite3.connect(":memory:")
    db.row_factory = sqlite3.Row
    db.executescript(base_schema)
    with sqlite3.connect(":memory:") as code:
        code.executescript(code_schema)
        db.execute("ATTACH ':memory:' AS code")
        db.deserialize(code.serialize(), name="code")
    try:
        yield db
    finally:
        db.close()


@pytest.fixture
def project(tmp_path: Path, file_index: sqlite3.Connection) -> sqlite3.Connection:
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
    db = file_index
    db.executemany(
        "INSERT INTO code.code_file(path,digest,status) VALUES (?,?,'excluded')", digests.items()
    )
    db.execute(
        "UPDATE code.code_file SET part='pkg',status='indexed',definitions=0 "
        "WHERE path='src/empty.py'"
    )
    db.execute(
        "UPDATE code.code_file SET part='pkg',status='partial',definitions=1,tests=1,"
        "calls=1,unlinked_calls=1 WHERE path='src/test.py'"
    )
    db.execute(
        "INSERT INTO code.code_file_gap(seq,path,part,kind,reason,body) "
        "VALUES (0,'src/test.py','pkg','source_resolution_gap','missing target',?)",
        (json.dumps({"id": "g", "line": 2, "reason": "missing target"}),),
    )
    db.execute("INSERT INTO source_file(file_id,path) VALUES (1,'src/test.py')")
    db.execute("INSERT INTO location VALUES (1,'ref',1,1,2,1)")
    db.execute(
        "INSERT INTO element(id,name,kind,parent,source_loc_id,is_test,body) "
        "VALUES ('a','test.test_text','function','test',1,1,?)",
        (json.dumps({"declaration_evidence": [{"line": 1, "end_line": 2}]}),),
    )
    return db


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


def test_replaced_link_cannot_expand_scope(project: sqlite3.Connection, tmp_path: Path) -> None:
    original = tmp_path / "README.md"
    original.rename(tmp_path / "outside")
    original.symlink_to(tmp_path / "outside")
    with pytest.raises(ValueError):
        search_code(project, tmp_path, "intro", False, [], "", True, 0)


def test_unknown_capabilities_and_unlocated_gap(
    tmp_path: Path, file_index: sqlite3.Connection
) -> None:
    db = file_index
    db.execute(
        "INSERT INTO code.code_file(path,status,digest) VALUES ('a.py','unknown',?),"
        "('missing.py','missing',NULL)",
        ("0" * 64,),
    )
    db.execute(
        "INSERT INTO code.code_file_gap(seq,kind,reason,body) "
        "VALUES (0,'unsupported','unlocated','{}')"
    )
    answer = check_index_coverage(db, tmp_path, [], [])
    unknown, missing = answer["items"]
    assert unknown["status"] == "unknown"
    assert unknown["calls"] is None
    assert answer["unlocated_gaps"] == 1
    assert missing["status"] == "missing" and missing["digest"] is None


def test_check_index_coverage_surfaces_matching_project_gaps(
    tmp_path: Path, file_index: sqlite3.Connection
) -> None:
    db = file_index
    db.execute(
        "INSERT INTO code.code_file(path,part,status,digest) VALUES "
        "('frontend/src/utils/storage/a.ts','web','partial',?),"
        "('backend/app.py','api','complete',?)",
        ("0" * 64, "1" * 64),
    )
    limit = "frontend/tsconfig.json: produces 64.1 MiB of index data. The limit is 64 MiB."
    db.execute(
        "INSERT INTO code.code_file_gap(seq,part,kind,reason,body) "
        "VALUES (0,'web','project_gap',?,?)",
        (limit, json.dumps({"subjects": ["frontend/tsconfig.json"]})),
    )
    hit = check_index_coverage(db, tmp_path, [], ["frontend/src/utils/storage"])
    assert hit["unlocated_gaps"] == 1
    assert hit["project_gaps_total"] == 1
    assert hit["project_gaps_truncated"] is False
    assert hit["project_gaps"][0]["reason"] == limit

    miss = check_index_coverage(db, tmp_path, ["backend/app.py"], [])
    assert miss["unlocated_gaps"] == 1
    assert "project_gaps" not in miss

    # Sibling directory prefix must not match frontend/tsconfig.json.
    sibling = check_index_coverage(db, tmp_path, [], ["frontend-v2/a.ts"])
    assert "project_gaps" not in sibling

    # Unscoped query returns project gaps.
    unscoped = check_index_coverage(db, tmp_path, [], [])
    assert unscoped["project_gaps_total"] == 1

    # Gap whose part has no code_file row still matches via _subject_covers.
    db.execute(
        "INSERT INTO code.code_file_gap(seq,part,kind,reason,body) "
        "VALUES (1,'orphan','project_gap',?,?)",
        ("orphan project gap", json.dumps({"subjects": ["frontend/tsconfig.json"]})),
    )
    orphan_hit = check_index_coverage(db, tmp_path, [], ["frontend/src/utils/storage"])
    assert {g["part"] for g in orphan_hit["project_gaps"]} == {"web", "orphan"}

    # scopes=['.'] yields prefix '' and must remain unscoped (including with paths).
    dot_scope = check_index_coverage(db, tmp_path, [], ["."])
    assert {g["part"] for g in dot_scope["project_gaps"]} == {"web", "orphan"}
    dot_and_path = check_index_coverage(db, tmp_path, ["backend/app.py"], ["."])
    assert {g["part"] for g in dot_and_path["project_gaps"]} == {"web", "orphan"}

    # Root-level subject (tsconfig.json) covers scoped queries elsewhere.
    long_reason = "r" * 301
    db.execute(
        "INSERT INTO code.code_file_gap(seq,part,kind,reason,body) "
        "VALUES (2,'root_only','project_gap',?,?)",
        (long_reason, json.dumps({"subjects": ["tsconfig.json"]})),
    )
    root_hit = check_index_coverage(db, tmp_path, ["backend/app.py"], [])
    assert root_hit["project_gaps_total"] == 1
    assert root_hit["project_gaps_truncated"] is False
    assert root_hit["project_gaps"][0]["part"] == "root_only"
    assert root_hit["project_gaps"][0]["reason"] == "r" * 300
    assert root_hit["project_gaps"][0]["reason_truncated"] is True

    # Exactly 300 characters must not set reason_truncated (AD-3023 boundary).
    db.execute(
        "INSERT INTO code.code_file_gap(seq,part,kind,reason,body) "
        "VALUES (11,'exact_300','project_gap',?,?)",
        ("e" * 300, json.dumps({"subjects": ["exact300/tsconfig.json"]})),
    )
    exact_hit = check_index_coverage(db, tmp_path, [], ["exact300"])
    exact_row = next(g for g in exact_hit["project_gaps"] if g["part"] == "exact_300")
    assert exact_row["reason"] == "e" * 300
    assert exact_row["reason_truncated"] is False

    # Nested subproject gap matches an enclosing scope prefix, never a sibling prefix.
    db.execute(
        "INSERT INTO code.code_file_gap(seq,part,kind,reason,body) "
        "VALUES (12,'nested','project_gap',?,?)",
        ("nested project gap", json.dumps({"subjects": ["frontend/apps/web/tsconfig.json"]})),
    )
    nested_hit = check_index_coverage(db, tmp_path, [], ["frontend"])
    assert "nested" in {g["part"] for g in nested_hit["project_gaps"]}
    nested_sibling = check_index_coverage(db, tmp_path, [], ["frontend-v2"])
    assert "nested" not in {g["part"] for g in nested_sibling.get("project_gaps", [])}

    # Multiple project_gap rows exceeding the 2048-byte budget set project_gaps_truncated.
    for seq in range(3, 12):
        db.execute(
            "INSERT INTO code.code_file_gap(seq,part,kind,reason,body) "
            "VALUES (?,'bulk','project_gap',?,?)",
            (seq, f"gap-{seq}-" + "x" * 280, json.dumps({"subjects": ["tsconfig.json"]})),
        )
    truncated = check_index_coverage(db, tmp_path, ["backend/app.py"], [])
    assert truncated["project_gaps_truncated"] is True
    assert truncated["project_gaps_total"] == 10
    assert len(truncated["project_gaps"]) < truncated["project_gaps_total"]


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


def test_regex_ignores_phantom_line_after_terminal_newline(
    project: sqlite3.Connection, tmp_path: Path
) -> None:
    result = search_code(project, tmp_path, "^$", True, ["src", "test.toml"], "", True, 0)
    assert result["items"] == []
