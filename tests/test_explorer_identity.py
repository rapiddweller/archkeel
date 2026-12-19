# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check that the Explorer overview restates the identity that the core measured."""

import json
import sqlite3
from pathlib import Path

from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.query.projections import ProjectionCache
from archkeel.explorer.records.rows import frame_summary
from archkeel.explorer.verification.results import read_windows

HEAD = "a" * 40


def _store(
    db: sqlite3.Connection,
    schema: str,
    *,
    kind: str = "discovery",
    root: Path = Path("."),
    revision: str | None = None,
    digest: str | None = None,
    head: str | None = None,
) -> None:
    db.executescript(schema)
    db.execute(
        "INSERT INTO snapshot_meta(format_version,layer,artifact_kind,evidence_key,"
        "decision_key,root,contract_revision,contract_digest,built_at_head,complete) "
        "VALUES (?,'base',?,'tree','contract',?,?,?,?,1)",
        (CURRENT_STORE_FORMAT, kind, str(root.resolve()), revision, digest, head),
    )


def test_verdict_reads_the_revision_without_transferring_the_findings(native_schema: str) -> None:
    db = sqlite3.connect(":memory:")
    _store(db, native_schema, kind="verification", revision="r" * 64, head=HEAD)
    db.execute(
        "INSERT INTO violation(id,rule,status,body_json) VALUES ('1','R','FAIL',?)",
        (json.dumps("x" * 100_000),),
    )
    sizes: list[int] = []

    def measure(_cursor: sqlite3.Cursor, row: tuple) -> tuple:
        sizes.append(len(json.dumps(row)))
        return row

    db.row_factory = measure
    assert frame_summary(db) == ("r" * 64, HEAD, None)
    assert sum(sizes) < 1000
    db.close()


def test_windows_skip_unrelated_findings_and_keep_cursor_order(
    tmp_path: Path, native_schema: str
) -> None:
    db = sqlite3.connect(":memory:")
    _store(db, native_schema, kind="verification")
    db.execute(
        "INSERT INTO violation(id,rule,status,body_json) VALUES ('1','R','FAIL',?)",
        (json.dumps("x" * 100_000),),
    )
    db.executemany(
        "INSERT INTO verification_window(rule,id,window_kind,body_json) VALUES ('W',?,'runtime',?)",
        [
            (name, json.dumps({"id": name, "component": {}, "cause": "runtime"}))
            for name in ("z", "a", "m")
        ],
    )
    sizes: list[int] = []

    def measure(_cursor: sqlite3.Cursor, row: tuple) -> tuple:
        sizes.append(len(json.dumps(row)))
        return row

    db.row_factory = measure
    first = read_windows(db, tmp_path, {"limit": 2}, {}, "snap", None)
    last = read_windows(db, tmp_path, {"cursor": first["next_cursor"]}, {}, "snap", None)
    assert [item["window"]["id"] for item in first["items"] + last["items"]] == ["a", "m", "z"]
    assert first["total"] == last["total"] == 3 and last["next_cursor"] is None
    assert sum(sizes) < 2000
    db.close()


def _part(part: str, digest: str, *, head: str = HEAD, dirty: bool = False) -> tuple:
    return part, head, int(dirty), digest


def _overview(
    tmp_path: Path,
    native_schema: str,
    *coverage: tuple,
    name: str = "identity",
    kind: str = "discovery",
    revision: str | None = None,
    digest: str | None = None,
) -> dict:
    path = tmp_path / f"{name}.sqlite"
    with sqlite3.connect(path) as db:
        _store(db, native_schema, kind=kind, root=tmp_path, revision=revision, digest=digest)
        db.executemany(
            "INSERT INTO coverage_part(part,built_at_head,built_dirty,source_digest) "
            "VALUES (?,?,?,?)",
            coverage,
        )
    return query(path, tmp_path, "overview", {})["identity"]


def test_a_measured_snapshot_restates_the_identity_of_the_core(
    tmp_path: Path, native_schema: str
) -> None:
    assert _overview(
        tmp_path,
        native_schema,
        _part("core", "d1", dirty=True),
        _part("studio", "d2", dirty=True),
        digest="c1",
    ) == {
        "git_head": HEAD,
        "dirty": True,
        "parts": [
            {"part": "core", "git_head": HEAD, "dirty": True, "source_digest": "d1"},
            {"part": "studio", "git_head": HEAD, "dirty": True, "source_digest": "d2"},
        ],
        "contract_digest": "c1",
        "contract_revision": None,
    }


def test_parts_that_disagree_state_no_common_revision(tmp_path: Path, native_schema: str) -> None:
    identity = _overview(
        tmp_path,
        native_schema,
        _part("core", "d1"),
        _part("studio", "d2", head="b" * 40, dirty=True),
    )
    assert identity["git_head"] is None and identity["dirty"] is None
    assert [part["git_head"] for part in identity["parts"]] == [HEAD, "b" * 40]


def test_cached_overview_keeps_parts_separate_from_caller_edits(
    tmp_path: Path, native_schema: str
) -> None:
    expected = _overview(tmp_path, native_schema, _part("core", "d1"))
    cache = ProjectionCache()
    path = tmp_path / "identity.sqlite"
    first = query(path, tmp_path, "overview", {}, verification_cache=cache)
    first["identity"]["parts"][0]["source_digest"] = "changed"
    assert query(path, tmp_path, "overview", {}, verification_cache=cache)["identity"] == expected


def test_missing_coverage_invents_nothing(tmp_path: Path, native_schema: str) -> None:
    empty = {
        "git_head": None,
        "dirty": None,
        "parts": [],
        "contract_digest": None,
        "contract_revision": None,
    }
    assert _overview(tmp_path, native_schema) == empty
    assert _overview(tmp_path, native_schema, name="no-coverage", kind="verification") == empty


def test_a_target_states_only_its_contract_revision(tmp_path: Path, native_schema: str) -> None:
    path = tmp_path / "target.sqlite"
    layers = {"part": "app", "layers": ["delivery", "domain"]}
    rules = [{"id": "delivery-depends-on-domain"}]
    declarations = {"components": 2}
    contract = {"component": "app"}
    with sqlite3.connect(path) as db:
        _store(db, native_schema, kind="target", revision="rev-digest", root=tmp_path)
        db.execute(
            "INSERT INTO contract_revision(digest,files_json,rules_json,declarations_json) "
            "VALUES ('rev-digest','{}',?,?)",
            (json.dumps(rules), json.dumps(declarations)),
        )
        db.execute(
            "INSERT INTO declared_layers(seq,part,layers_json,body_json) VALUES (0,'app',?,?)",
            (json.dumps(layers["layers"]), json.dumps(layers)),
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) VALUES ('system','App','system','',?)",
            (json.dumps({"contract_path": ".archkeel.json"}),),
        )
        db.execute(
            "INSERT INTO declared_document(path,component_id,body_json) "
            "VALUES ('.archkeel.json','app',?)",
            (json.dumps(contract),),
        )
    result = query(path, tmp_path, "overview", {})
    identity = result["identity"]
    assert identity["contract_revision"] == "rev-digest"
    assert identity["git_head"] is None and identity["parts"] == []
    assert result["layers"] == [layers]
    assert result["store_layers"] == {
        "present": ["base"],
        "code": "not_requested",
        "code_error": None,
    }
    assert result["declared_rules"] == rules
    assert result["declarations"] == declarations
    assert result["contract_path"] == ".archkeel.json"
    assert result["contract_document"] == contract


def test_a_verification_snapshot_restates_contract_revision(
    tmp_path: Path, native_schema: str
) -> None:
    identity = _overview(
        tmp_path,
        native_schema,
        _part("core", "d1"),
        name="verified-rev",
        kind="verification",
        revision="r" * 64,
        digest="c1",
    )
    assert identity["contract_revision"] == "r" * 64
    assert identity["contract_digest"] == "c1"
