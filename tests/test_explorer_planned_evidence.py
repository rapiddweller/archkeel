# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A planned operation needs a unique definition, not an observed reference."""

import json
import sqlite3

import pytest
from test_explorer_review_query import make_repo, provider_ops, req, resolve_core_bin, scan_repo

from archkeel.explorer_map_relations import _has_observed_impl
from archkeel.explorer_queries import query


@pytest.fixture(scope="session")
def core_bin():
    return resolve_core_bin()


@pytest.fixture(scope="session")
def studio_assets():
    pass


@pytest.fixture
def db():
    with sqlite3.connect(":memory:") as connection:
        connection.execute(
            "CREATE TABLE element(id TEXT PRIMARY KEY,name TEXT,kind TEXT,parent TEXT,body TEXT)"
        )
        connection.execute(
            "CREATE TABLE relation(id TEXT PRIMARY KEY,source TEXT,target TEXT,kind TEXT,body TEXT)"
        )
        connection.execute(
            "INSERT INTO element VALUES (?,?,?,?,?)",
            ("module:pkg.mod", "pkg.mod", "module", "system", json.dumps({"fact_id": "FILE-1"})),
        )
        yield connection


def definition(db, *, id="DEF-1", module_file=None):
    body = {
        "id": f"definition:{id}",
        "fact_id": id,
        "module": "pkg.mod",
        "module_file": module_file,
        "part": None,
    }
    db.execute(
        "INSERT INTO element VALUES (?,?,?,?,?)",
        (f"definition:{id}", "pkg.mod.run", "function", "module:pkg.mod", json.dumps(body)),
    )


def test_unique_definition_needs_file_identity(db):
    definition(db, module_file={"kind": "observed", "id": "FILE-1"})
    assert _has_observed_impl(db, "pkg.mod:run") is True


@pytest.mark.parametrize("kind", ["import_site", "inferred_receiver"])
def test_reference_is_not_a_definition(db, kind):
    body = json.dumps({"target_module": "pkg.mod", "symbol": "run"})
    db.execute("INSERT INTO relation VALUES (?,?,?,?,?)", ("rel-1", "a", "b", kind, body))
    assert _has_observed_impl(db, "pkg.mod:run") is not True


@pytest.mark.parametrize(
    "file", [None, {"kind": "observed", "id": "FILE-other"}, {"kind": "unknown"}]
)
def test_missing_or_unmatched_identity_is_unknown(db, file):
    definition(db, module_file=file)
    assert _has_observed_impl(db, "pkg.mod:run") is None


def test_ambiguous_definitions_are_unknown(db):
    file = {"kind": "observed", "id": "FILE-1"}
    definition(db, module_file=file)
    definition(db, id="DEF-2", module_file=file)
    assert _has_observed_impl(db, "pkg.mod:run") is None


@pytest.mark.parametrize("unauthorized", [False, True])
def test_real_scan_preserves_planned_import_and_core_verdict(
    tmp_path, core_bin, monkeypatch, unauthorized
):
    root = tmp_path / "repo"
    source = "from app.provider.api import planned_op" + (", other" if unauthorized else "") + "\n"
    make_repo(
        root,
        source,
        "def other():\n    pass\n",
        provider_ops(("planned_op", "planned")),
        req(["api.planned_op"]),
    )
    snapshot, fingerprint = scan_repo(root, tmp_path / "cache", core_bin, monkeypatch)
    current, digests = fingerprint()
    before = query(snapshot, root, "verification", {}, current=current, digests=digests)[
        "verification"
    ]
    review = query(
        snapshot,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider"},
        current=current,
        digests=digests,
    )
    after = query(snapshot, root, "verification", {}, current=current, digests=digests)[
        "verification"
    ]
    assert before == after
    assert before["status"] == ("FAIL" if unauthorized else "UNKNOWN")
    assert before["counts"][before["status"]] > 0
    assert review["condition_counts"]["planned_unobserved"] == 1
    assert review["planned_declarations"][0]["binding"] == "app.provider.api:planned_op"
    with sqlite3.connect(snapshot) as connection:
        assert connection.execute(
            "SELECT 1 FROM relation WHERE kind='import_site' "
            "AND json_extract(body,'$.target_module')='app.provider.api' "
            "AND json_extract(body,'$.symbol')='planned_op'"
        ).fetchone()


def test_real_scan_unique_definition(tmp_path, core_bin, monkeypatch):
    root = tmp_path / "repo"
    make_repo(
        root,
        "from app.provider.api import planned_op\n",
        "def planned_op():\n    pass\n",
        provider_ops(("planned_op", "planned")),
        req(["api.planned_op"]),
    )
    snapshot, fingerprint = scan_repo(root, tmp_path / "cache", core_bin, monkeypatch)
    current, digests = fingerprint()
    review = query(
        snapshot,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider"},
        current=current,
        digests=digests,
    )
    assert review["condition_counts"]["planned_unobserved"] == 0
    assert review["planned_declarations"] == []
